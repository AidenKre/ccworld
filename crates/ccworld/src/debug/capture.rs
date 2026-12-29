//! A running log for unit tests: runs a closure with the process-wide log on at a level, in a
//! temporary directory under a fake home, and hands back what was written.
//!
//! The log is process-wide and unit tests run side by side, so captures take turns, and a
//! `capture` can hold lines that other tests wrote meanwhile: a test looks for its own line
//! by a value no other test uses, never counts lines. Where the event has no such value,
//! `capture_own` leaves out what other threads write.
//!
//! Must not know: any event.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::{self, ThreadId};

use super::{Level, Settings, files, start};
use crate::sys::read_capped;
use crate::testutil::TempDir;

/// The home directory every capture runs under.
pub const HOME: &str = "/work/ada";

/// The most a capture reads from one log file; a test log is a few kilobytes.
const MAX_LOG_BYTES: u64 = 8 << 20;

/// One capture at a time.
static TURN: Mutex<()> = Mutex::new(());

/// The only thread whose events are written, while a `capture_own` runs.
static ONLY: Mutex<Option<ThreadId>> = Mutex::new(None);

/// Whether the running capture leaves out the calling thread's events.
pub(super) fn left_out() -> bool {
    let only = *ONLY.lock().unwrap_or_else(PoisonError::into_inner);
    only.is_some_and(|id| id != thread::current().id())
}

/// Writes every thread's events again when dropped, also when the work panics.
struct Everyone;

impl Drop for Everyone {
    fn drop(&mut self) {
        *ONLY.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// Holds the turn, so that no capture runs while a test looks at the log being off.
pub fn exclusive() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a capture wrote.
pub struct Captured {
    /// Every line, oldest first.
    pub lines: Vec<String>,
}

impl Captured {
    /// The lines of `area` and `event` that also contain `needle`, a value that only the
    /// caller's own event can carry.
    pub fn find(&self, area: &str, event: &str, needle: &str) -> Vec<&str> {
        let head = format!(r#""area":"{area}","event":"{event}""#);
        self.lines
            .iter()
            .map(String::as_str)
            .filter(|l| l.contains(&head) && l.contains(needle))
            .collect()
    }

    /// All the lines as one text.
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }
}

/// Runs `work` with the log on at `level` and returns what it wrote. The log has ended, and
/// everything queued is on the disk, when this returns.
pub fn capture(level: Level, work: impl FnOnce()) -> Captured {
    run(&exclusive(), level, work)
}

/// As `capture`, but only the calling thread's events are written, so lines can be counted
/// and taken by position. Not for work that logs from a thread it starts.
pub fn capture_own(level: Level, work: impl FnOnce()) -> Captured {
    let turn = exclusive();
    let _everyone = Everyone;
    *ONLY.lock().unwrap_or_else(PoisonError::into_inner) = Some(thread::current().id());
    run(&turn, level, work)
}

/// A capture by the holder of the turn.
fn run(_turn: &MutexGuard<'static, ()>, level: Level, work: impl FnOnce()) -> Captured {
    let dir = TempDir::new("debug-capture");
    let settings = Settings::new(dir.path().to_path_buf(), level, 1, HOME.to_string());
    let guard = start(Some(settings)).unwrap().unwrap();
    work();
    drop(guard);
    let lines = files::list(dir.path())
        .iter()
        .flat_map(|p| {
            read_capped(p, MAX_LOG_BYTES)
                .unwrap_or_default()
                .unwrap_or_default()
                .lines()
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect();
    Captured { lines }
}
