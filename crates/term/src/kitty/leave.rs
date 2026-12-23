//! Giving the screen back: what is written and restored on the way out, and the input thrown
//! away while it happens.
//!
//! Must not know: the app's types, or what was drawn.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use super::Incoming;
use crate::tty::{LEAVE, Runner, UNMARK, restore, write_all_blocking};

/// How long standard input must stay quiet before the exit goes on: a report the terminal
/// had already sent when `LEAVE` switched them off arrives within this.
pub(super) const EXIT_QUIET: Duration = Duration::from_millis(20);

/// The most the exit waits for input to go quiet, so a held key cannot keep it here.
pub(super) const EXIT_WAIT: Duration = Duration::from_millis(200);

/// Throws away what arrives on `incoming` until it has been quiet for `quiet`, or `wait`
/// has passed. The reader thread takes it from the tty while raw mode is still on, so it is
/// neither echoed nor left for the shell.
pub(super) fn read_out(incoming: &mpsc::Receiver<Incoming>, quiet: Duration, wait: Duration) {
    let begun = Instant::now();
    while begun.elapsed() < wait && incoming.recv_timeout(quiet).is_ok() {}
}

/// Writes `LEAVE` and `UNMARK` to `out`, then restores `saved` with `runner` when there is one. Failures
/// are passed over: nothing can be done about them, and the restore must still be tried.
pub fn put_back(out: &mut dyn Write, runner: &dyn Runner, saved: Option<&str>) {
    put_back_after(out, runner, saved, || {});
}

/// `put_back`, running `settle` after `LEAVE` and `UNMARK` are written and before the settings come back.
pub(super) fn put_back_after(
    out: &mut dyn Write,
    runner: &dyn Runner,
    saved: Option<&str>,
    settle: impl FnOnce(),
) {
    match write_all_blocking(out, &[LEAVE, UNMARK].concat()) {
        Ok(()) | Err(_) => {}
    }
    settle();
    if let Some(saved) = saved {
        match restore(runner, saved) {
            Ok(()) | Err(_) => {}
        }
    }
}

/// `put_back`, but only on thread `owner` and only if `done` was not yet set, which it
/// then is: a panic on another thread must not take the screen from a loop still drawing.
pub fn put_back_once(
    out: &mut dyn Write,
    runner: &dyn Runner,
    saved: Option<&str>,
    (done, owner): (&AtomicBool, ThreadId),
) {
    if thread::current().id() == owner && !done.swap(true, Ordering::SeqCst) {
        put_back(out, runner, saved);
    }
}
