//! The logbook: a private file of when each session changed state, so that what happened while
//! the person was away can be told (docs/decisions/0188). [`Logbook`] compares each tick's view
//! with what was last logged and appends the difference; [`read`] gives a span of it back. One
//! ccworld at a time writes, the one holding the lock.
//!
//! Must not know: how it is shown, the terminal. It takes no text of a session: of a session
//! only the id and the kind of its state reach the file.

mod file;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

use crate::debug::{self, Level};
use crate::events::valid_session_id;
use crate::model::types::{Activity, FleetView, Session};
use crate::paths::Paths;

pub use file::{Entry, Kind, Reading, read};

/// How long an entry is kept: older ones are dropped when ccworld opens.
pub const KEEP_MS: u64 = 30 * 86_400_000;
/// The most the file may hold.
pub const MAX_BYTES: u64 = 1_000_000;
/// How often an open ccworld signs the file: a second under 5 minutes, so that the tick that
/// writes it is never later than that.
pub const SIGN_MS: u64 = 299_000;
/// How often a ccworld that is not writing tries to take over.
pub const RETRY_MS: u64 = 30_000;
/// How long after opening the first comparison is made. The first poll does not yet read the
/// events of a session that has been quiet, so its view can be wrong.
pub const SETTLE_MS: u64 = 1_000;

/// What was last logged of one session.
#[derive(Clone, Copy, Debug)]
struct Seen {
    kind: Kind,
    at_ms: u64,
}

/// The open lock file while this process holds its lock.
#[derive(Debug)]
struct Held(File);

/// Unlocks before the file closes: a child forked elsewhere shares the open file until it
/// execs, so closing alone could leave the lock held (issue #271).
impl Drop for Held {
    fn drop(&mut self) {
        // The close that follows releases it in the end.
        self.0.unlock().ok();
    }
}

/// The writing side of the logbook, held by the running app.
#[derive(Debug)]
pub struct Logbook {
    path: PathBuf,
    lock_path: PathBuf,
    /// Some while this ccworld is the one that writes.
    held: Option<Held>,
    /// When the lock was last tried.
    tried_ms: u64,
    opened_ms: u64,
    /// No comparison is made before this.
    compare_from_ms: u64,
    /// True until the first comparison after opening: what is missing then ended while
    /// ccworld was closed.
    opening: bool,
    signed_ms: u64,
    /// The file's length, to hold it under [`MAX_BYTES`] without asking.
    len: u64,
    /// The file may end in part of a line, which the next write has to end first.
    torn: bool,
    seen: BTreeMap<String, Seen>,
    /// The reset time of the last plan limit logged.
    limit_until_s: Option<u64>,
    complained: bool,
}

/// The kind of entry `activity` is logged as.
fn kind_of(activity: &Activity) -> Kind {
    match activity {
        Activity::Blocked { .. } => Kind::Blocked,
        Activity::Done { .. }
        | Activity::Background {
            agents: 0,
            seen: false,
            ..
        } => Kind::Finished,
        Activity::Background { agents: 0, .. } | Activity::Anchored { .. } => Kind::Idle,
        Activity::Working | Activity::Background { .. } => Kind::Working,
        Activity::Limited { .. } => Kind::Limited,
        Activity::CutOff { .. } => Kind::CutOff,
        Activity::Error { .. } => Kind::Failed,
    }
}

/// When the state of `session` began: what the model says, else `now_ms`. A turn's start is
/// when work began only if nothing was logged since.
fn began_ms(session: &Session, last_ms: Option<u64>, now_ms: u64) -> u64 {
    let turn = || {
        session
            .turn_started_ms
            .filter(|t| last_ms.is_none_or(|last| *t > last))
    };
    session.activity.since_ms().or_else(turn).unwrap_or(now_ms)
}

impl Logbook {
    /// Opens the logbook at `now_ms`. When no other ccworld writes it, this one does from now:
    /// what is too old is dropped and the opening is logged. A state directory that cannot be
    /// used leaves a logbook that writes nothing and tries again later.
    pub fn open(paths: &Paths, now_ms: u64) -> Logbook {
        let mut logbook = Logbook {
            path: paths.logbook_file(),
            lock_path: paths.logbook_lock(),
            held: None,
            tried_ms: now_ms,
            opened_ms: now_ms,
            compare_from_ms: now_ms.saturating_add(SETTLE_MS),
            opening: true,
            signed_ms: now_ms,
            len: 0,
            torn: false,
            seen: BTreeMap::new(),
            limit_until_s: None,
            complained: false,
        };
        logbook.take_over(now_ms);
        logbook
    }

    /// The file from `from_ms` to `to_ms`, both included, the entries in the order they were
    /// written: the order in which a session's states followed each other, which a state's
    /// time, when it began, does not always keep.
    pub fn written(&self, from_ms: u64, to_ms: u64) -> io::Result<Reading> {
        file::read_written(&self.path, from_ms, to_ms)
    }

    /// Logs what differs in `view` from what was last logged. `probe_failed` says that a
    /// session missing from the view may still run. A tick with nothing to log makes no system
    /// call and allocates nothing.
    pub fn note(&mut self, view: &FleetView, probe_failed: bool, now_ms: u64) {
        if self.held.is_none() {
            // Either way round, so that a clock stepped back does not put the retry off.
            if now_ms.abs_diff(self.tried_ms) < RETRY_MS {
                return;
            }
            self.take_over(now_ms);
            if self.held.is_none() {
                return;
            }
        }
        let mut new = String::new();
        if now_ms < self.signed_ms || now_ms - self.signed_ms >= SIGN_MS {
            self.signed_ms = now_ms;
            file::push(&mut new, now_ms, Kind::Sign, None, None);
        }
        if now_ms >= self.compare_from_ms || now_ms < self.opened_ms {
            self.compare(view, probe_failed, now_ms, &mut new);
        }
        if !new.is_empty() {
            self.append(&new, now_ms);
        }
    }

    /// Logs the closing, when this ccworld is the writer, and lets another one take over.
    pub fn close(mut self, now_ms: u64) {
        if self.held.is_some() {
            let mut new = String::new();
            file::push(&mut new, now_ms, Kind::Closed, None, None);
            self.append(&new, now_ms);
        }
    }

    /// Adds to `new` a line for each difference between `view` and what was last logged.
    fn compare(&mut self, view: &FleetView, probe_failed: bool, now_ms: u64, new: &mut String) {
        let mut found = 0;
        for session in view.sessions() {
            let kind = kind_of(&session.activity);
            let Some(last) = self.seen.get_mut(session.id.as_str()) else {
                // An id that is not one could be any text, and none of that is kept.
                if valid_session_id(&session.id) {
                    let id = Some(session.id.as_str());
                    file::push(new, now_ms, Kind::Arrived, id, None);
                    let mut at_ms = now_ms;
                    if kind != Kind::Idle {
                        at_ms = began_ms(session, None, now_ms);
                        file::push(new, at_ms, kind, id, None);
                    }
                    self.seen.insert(session.id.clone(), Seen { kind, at_ms });
                    found += 1;
                }
                continue;
            };
            found += 1;
            if last.kind == kind {
                continue;
            }
            let at_ms = began_ms(session, Some(last.at_ms), now_ms);
            // A turn the person has already looked at is not finished again: after a restart,
            // or in a second ccworld, the model cannot know it was seen.
            if kind == Kind::Finished && last.kind == Kind::Idle && at_ms <= last.at_ms {
                continue;
            }
            file::push(new, at_ms, kind, Some(&session.id), None);
            *last = Seen { kind, at_ms };
        }
        if found < self.seen.len() && !probe_failed {
            let at_ms = if self.opening { self.opened_ms } else { now_ms };
            self.seen.retain(|id, _| {
                let live = view.session(id).is_some();
                if !live {
                    file::push(new, at_ms, Kind::Left, Some(id), None);
                }
                live
            });
        }
        if let Some(limit) = &view.plan_limit
            && self.limit_until_s != Some(limit.resets_at_s)
        {
            self.limit_until_s = Some(limit.resets_at_s);
            // It may have been hit while no ccworld was open: the sessions under it say when.
            let hit_ms = view.sessions().filter_map(|s| match s.activity {
                Activity::Limited {
                    resets_at_s,
                    since_ms,
                } if resets_at_s == limit.resets_at_s => Some(since_ms),
                _ => None,
            });
            let at_ms = hit_ms.min().unwrap_or(now_ms);
            file::push(new, at_ms, Kind::PlanLimit, None, self.limit_until_s);
        }
        self.opening = false;
    }

    /// Tries the lock and, when it is got, reads back what was last logged.
    fn take_over(&mut self, now_ms: u64) {
        self.tried_ms = now_ms;
        match self.try_lock() {
            Ok(Some(held)) => self.held = Some(held),
            // Whoever writes has logged what changed while none was open.
            Ok(None) => {
                self.opening = false;
                self.compare_from_ms = 0;
                return;
            }
            Err(e) => return self.complain(&e),
        }
        match file::load(&self.path) {
            Ok(loaded) => {
                (self.len, self.torn) = (loaded.len, loaded.torn);
                self.seen.clear();
                self.limit_until_s = None;
                for entry in loaded.entries() {
                    self.replay(entry);
                }
                let cutoff = now_ms.saturating_sub(KEEP_MS);
                let opening = self.opening;
                let over = loaded.len > MAX_BYTES;
                if over || (opening && loaded.holds_older(cutoff)) {
                    // As ccworld opens nothing is drawn yet, so the copy may be synced.
                    let synced = now_ms == self.opened_ms;
                    match loaded.rewrite(&self.path, cutoff, over, synced) {
                        Ok(len) => (self.len, self.torn) = (len, false),
                        Err(e) => self.complain(&e),
                    }
                }
            }
            Err(e) => self.complain(&e),
        }
        self.signed_ms = now_ms;
        let mut new = String::new();
        // A takeover is not an opening: this ccworld was open all along.
        let kind = if self.opening {
            Kind::Opened
        } else {
            Kind::Sign
        };
        file::push(&mut new, now_ms, kind, None, None);
        self.append(&new, now_ms);
    }

    /// Takes in one entry read back from the file.
    fn replay(&mut self, (entry, until_s): (Entry, Option<u64>)) {
        let kind = match entry.kind {
            // A session that arrived and logged nothing else was idle.
            Kind::Arrived => Kind::Idle,
            Kind::PlanLimit => {
                self.limit_until_s = until_s;
                return;
            }
            other => other,
        };
        let Some(id) = entry.id else { return };
        if kind == Kind::Left {
            self.seen.remove(&id);
        } else {
            let at_ms = entry.at_ms;
            self.seen.insert(id, Seen { kind, at_ms });
        }
    }

    /// The lock, when no other process holds it.
    fn try_lock(&self) -> io::Result<Option<Held>> {
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(&self.lock_path)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Held(file))),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    /// Appends the whole lines `new`, first dropping the oldest when they would not fit.
    /// Nothing is synced.
    fn append(&mut self, new: &str, now_ms: u64) {
        let added = new.len() as u64 + u64::from(self.torn);
        if self.len + added > MAX_BYTES {
            let trimmed = file::load(&self.path).and_then(|loaded| {
                loaded.rewrite(&self.path, now_ms.saturating_sub(KEEP_MS), true, false)
            });
            match trimmed {
                Ok(len) => (self.len, self.torn) = (len, false),
                // Not appended to either: the cap holds.
                Err(e) => return self.complain(&e),
            }
        }
        match file::append(&self.path, new, self.torn) {
            Ok(written) => {
                self.len += written;
                self.torn = false;
            }
            Err(e) => {
                self.torn = true;
                self.complain(&e);
            }
        }
    }

    /// Says once in the debug log that the file cannot be used, by the kind of error and with
    /// no path.
    fn complain(&mut self, error: &io::Error) {
        if !self.complained {
            self.complained = true;
            debug::log(Level::Warn, "logbook", "unusable", || {
                vec![debug::field("kind", format!("{:?}", error.kind()))]
            });
        }
    }
}
