//! The keeper's token usage summary: refreshed from the transcripts within a second when the
//! keeper is prompted, and written beside the keeper's instructions (docs/decisions/0050).
//!
//! The refresh never reads the transcripts for the first time: until the worker of a running
//! ccworld has made that first reading, the summary says so. It is written only into the
//! built-in keeper's directory, which ccworld made private; a directory of the user's own is
//! not touched.
//!
//! Must not know: how the status line is made, terminal bytes, or the real clock.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use crate::claude::cleanup_setting;
use crate::claude::tokens_file;
use crate::clock::{DateFn, Offsets};
use crate::keeper_profile::builtin_profile;
use crate::paths::Paths;
use crate::sys::{ensure_private_dir, write_atomic};
use crate::tokens::ingest::{Budget, Collector, Pass, Progress, Settings, scan};
use crate::tokens::summary::{self, Facts, Sizes, State};
use crate::tokens::{History, Ledger};

/// How long the hook waits for the history's lock, in milliseconds: the worker holds it for a
/// pass of about 150 ms at the most.
pub const LOCK_WAIT_MS: u64 = 300;

/// How long the hook reads transcripts, in milliseconds. With the lock wait and the zone
/// lookups the whole refresh stays near a second, and the prompt waits for it.
pub const READ_MS: u64 = 600;

/// The most the hook reads, in bytes.
pub const READ_BYTES: u64 = 16 << 20;

/// The time zone as the summary needs it: `date` is asked once for each instant, and not at
/// all after it has failed once, since the hook has a second to spend.
struct Zone<'a> {
    date: &'a DateFn,
    offsets: RefCell<Offsets>,
    answers: RefCell<BTreeMap<u64, i32>>,
    failed: Cell<bool>,
    now_s: u64,
}

impl<'a> Zone<'a> {
    fn new(date: &'a DateFn, now_s: u64) -> Zone<'a> {
        Zone {
            date,
            offsets: RefCell::new(Offsets::new()),
            answers: RefCell::new(BTreeMap::new()),
            failed: Cell::new(false),
            now_s,
        }
    }

    /// The offset at `s` if `date` says, never guessed.
    fn try_at(&self, s: u64) -> Option<i32> {
        if let Some(&offset) = self.answers.borrow().get(&s) {
            return Some(offset);
        }
        if self.failed.get() {
            return None;
        }
        let found = self.offsets.borrow_mut().try_at(s, self.date);
        match found {
            Some(offset) => {
                self.answers.borrow_mut().insert(s, offset);
            }
            None => self.failed.set(true),
        }
        found
    }

    /// The offset at `s`, or the one now when `date` does not say.
    fn at(&self, s: u64) -> i32 {
        self.try_at(s)
            .unwrap_or_else(|| self.offsets.borrow_mut().current(self.now_s, self.date))
    }
}

/// Refreshes the summary and writes it into the built-in keeper's directory; the file written.
/// `None` when that directory does not exist or is not private to `uid` (the keeper then runs
/// somewhere else, and nothing is promised), or the file cannot be written.
pub fn refresh(paths: &Paths, uid: u32, now_ms: u64, date: &DateFn) -> Option<PathBuf> {
    let directory = builtin_profile(paths).directory;
    fs::symlink_metadata(&directory).ok()?;
    ensure_private_dir(&directory, uid).ok()?;
    let zone = Zone::new(date, now_ms / 1000);
    let files = scan(&paths.projects_dir());
    let (history, state) = collect(paths, uid, now_ms, &zone, files.len());
    let cleanup = cleanup_setting::read(&paths.settings_file());
    let facts = Facts {
        state,
        sizes: Sizes::of(&files),
        cleanup: &cleanup,
        now_s: now_ms / 1000,
    };
    let text = summary::render(&history, &facts, &|s| zone.at(s));
    let file = directory.join(summary::FILE);
    write_atomic(&file, text.as_bytes(), 0o600).ok()?;
    Some(file)
}

/// The history as far as the hook can bring it up to date, and how current that is. `found`
/// is how many transcripts there are.
fn collect(paths: &Paths, uid: u32, now_ms: u64, zone: &Zone, found: usize) -> (History, State) {
    let mut collector = Collector::new(History::default(), Ledger::default());
    let settings = Settings {
        paths,
        uid,
        lock_wait_ms: LOCK_WAIT_MS,
        save_every_ms: 0,
        backfill: false,
    };
    let budget = Budget {
        bytes: READ_BYTES,
        until_ms: now_ms.saturating_add(READ_MS),
    };
    // The budget is judged on a clock that starts at the hook's own reading of the time.
    let started = Instant::now();
    let clock = || now_ms.saturating_add(elapsed_ms(started));
    let ran = collector.run(&settings, &budget, now_ms, &|s| zone.try_at(s), &clock);
    match ran {
        Ok(Pass {
            progress: Some(Progress::NoData),
            ..
        }) => (History::default(), State::NoData),
        Ok(Pass {
            progress: Some(progress),
            ..
        }) => {
            let history = collector.history().clone();
            let state = match progress {
                _ if !history.backfill_done => State::Unfinished,
                Progress::Reading { .. } => State::Behind,
                Progress::Ready | Progress::NoData => State::Current,
            };
            (history, state)
        }
        // The lock was busy: what was last saved is whole, and a little behind.
        Ok(Pass { progress: None, .. }) => {
            let dir = tokens_file::dir(&paths.state_dir);
            match tokens_file::read_saved(&dir) {
                Some(history) if history.backfill_done => (history, State::Behind),
                _ => (History::default(), unread(found)),
            }
        }
        Err(_) => (History::default(), unread(found)),
    }
}

/// Milliseconds since `since`.
fn elapsed_ms(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// The state when nothing could be had of the history.
fn unread(found: usize) -> State {
    if found == 0 {
        State::NoData
    } else {
        State::Unfinished
    }
}

#[cfg(test)]
mod tests;
