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
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};

use crate::claude::cleanup_setting;
use crate::claude::tokens_file;
use crate::clock::{DateFn, Offsets};
use crate::keeper_profile::builtin_profile;
use crate::paths::Paths;
use crate::prefs::PrefsFile;
use crate::sys::{ensure_private_dir, write_atomic};
use crate::tokens::ingest::{Budget, Collector, FileMeta, Pass, Progress, Settings, scan};
use crate::tokens::summary::{self, Facts, Sizes, State};
use crate::tokens::{History, Label, Labels, Ledger};

/// How long the hook waits for the history's lock, in milliseconds: the worker holds it for a
/// pass of about 150 ms at the most.
pub const LOCK_WAIT_MS: u64 = 300;

/// How long the hook may take to list and read transcripts, in milliseconds, counted from the
/// start of the refresh: the listing and the wait for the lock are inside it. With the zone
/// lookups the whole refresh stays near a second, and the prompt waits for it.
pub const READ_MS: u64 = 600;

/// How old a written summary may be before the hook writes it again, in milliseconds.
pub const FRESH_MS: u64 = 30_000;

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

/// Refreshes the summary of a keeper started in `directory` and writes it there; the file
/// written. `None` when `directory` is not the built-in keeper's, does not exist, or is not
/// private to `uid` (a keeper elsewhere is promised nothing), or the file cannot be written.
///
/// A summary written less than [`FRESH_MS`] before `now_ms` is kept as it is, and named: the
/// hook runs before every prompt, and a minute-old picture answers as well.
///
/// `keeper` is the keeper's own session: the history this refresh saves marks it as the
/// keeper, so the mark is kept even when no ccworld is running to give it.
pub fn refresh(
    paths: &Paths,
    uid: u32,
    directory: &Path,
    keeper: Option<&str>,
    now_ms: u64,
    date: &DateFn,
) -> Option<PathBuf> {
    let budget = Budget {
        bytes: READ_BYTES,
        until_ms: now_ms.saturating_add(READ_MS),
    };
    refresh_within(paths, uid, directory, keeper, now_ms, date, &budget)
}

/// [`refresh`] reading within `budget`.
fn refresh_within(
    paths: &Paths,
    uid: u32,
    directory: &Path,
    keeper: Option<&str>,
    now_ms: u64,
    date: &DateFn,
    budget: &Budget,
) -> Option<PathBuf> {
    // The budget is judged on a clock that starts here, at the hook's own reading of the time.
    let started = Instant::now();
    if directory != builtin_profile(paths).directory {
        return None;
    }
    fs::symlink_metadata(directory).ok()?;
    ensure_private_dir(directory, uid).ok()?;
    let file = directory.join(summary::FILE);
    if is_fresh(&file, now_ms) {
        return Some(file);
    }
    let zone = Zone::new(date, now_ms / 1000);
    let files = scan(&paths.projects_dir());
    let mut collector = Collector::new(History::default(), Ledger::default());
    // The hook answers within a second, and a repository lookup is not held to that budget.
    collector.find_repos(false);
    if let Some(keeper) = keeper {
        let mark = Label {
            keeper: true,
            ..Label::default()
        };
        collector.want_labels(Labels::from([(keeper.to_owned(), mark)]));
    }
    let settings = Settings {
        paths,
        uid,
        lock_wait_ms: LOCK_WAIT_MS,
        save_every_ms: 0,
        backfill: false,
    };
    let (history, state) = collect(collector, &settings, now_ms, started, &zone, &files, budget);
    let cleanup = cleanup_setting::read(&paths.settings_file());
    let facts = Facts {
        state,
        sizes: Sizes::of(&files),
        cleanup: &cleanup,
        now_s: now_ms / 1000,
        hours: PrefsFile::load(paths.prefs_file()).prefs().hours,
    };
    let text = summary::render(&history, &facts, &|s| zone.at(s));
    write_atomic(&file, text.as_bytes(), 0o600).ok()?;
    Some(file)
}

/// Whether `file` is a file of its own, not a link, written less than [`FRESH_MS`] before
/// `now_ms`. One stamped later than `now_ms` is not: the clock may have been set back, and a
/// summary that stays young for ever would never be written again.
fn is_fresh(file: &Path, now_ms: u64) -> bool {
    let Ok(meta) = fs::symlink_metadata(file) else {
        return false;
    };
    let written = meta
        .modified()
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .and_then(|since| u64::try_from(since.as_millis()).ok());
    meta.is_file()
        && written.is_some_and(|at| now_ms.checked_sub(at).is_some_and(|age| age < FRESH_MS))
}

/// The history as far as `collector` can bring it up to date under `settings` within `budget`,
/// and how current that is. `files` are the transcripts there are.
fn collect(
    mut collector: Collector,
    settings: &Settings,
    now_ms: u64,
    started: Instant,
    zone: &Zone,
    files: &[FileMeta],
    budget: &Budget,
) -> (History, State) {
    let found = files.len();
    let clock = || now_ms.saturating_add(elapsed_ms(started));
    let ran = collector.run_listed(files, settings, budget, now_ms, &|s| zone.try_at(s), &clock);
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
            let dir = tokens_file::dir(&settings.paths.state_dir);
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
