//! The signals that end ccworld: noted for the loop, so that the terminal is put back.
//!
//! Must not know: the terminal or what is on it.

use signal_hook::consts::{SIGHUP, SIGQUIT, SIGTERM};
use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

/// Makes SIGTERM, SIGHUP and SIGQUIT store their number in `number` instead of ending the
/// process, so the loop can return and `Kitty`'s drop can put the terminal back. The handler
/// does nothing else: restoring from inside it would not be safe. A second signal of the same kind,
/// arriving once the first has been stored, ends the process with status 1, so a loop that hangs
/// cannot ignore a kill, and it leaves the first number in place. A signal of another kind
/// stores its own number over the first, since the flag API has no store-if-zero;
/// `first_signal` keeps the first number once it has been read.
pub fn register_signals(number: &Arc<AtomicUsize>) -> io::Result<()> {
    for signal in [SIGTERM, SIGHUP, SIGQUIT] {
        // One flag per signal: a different signal arriving before the loop has returned must
        // not end the process ahead of the restore.
        let seen = Arc::new(AtomicBool::new(false));
        // Registered before the setters so that the first signal finds `seen` clear.
        signal_hook::flag::register_conditional_shutdown(signal, 1, Arc::clone(&seen))?;
        signal_hook::flag::register_usize(
            signal,
            Arc::clone(number),
            usize::try_from(signal).unwrap_or(0),
        )?;
        signal_hook::flag::register(signal, Arc::clone(&seen))?;
    }
    Ok(())
}

/// The number in `number`, 0 being none, except that once one has been read it is kept in
/// `first` and returned from then on, so a signal of another kind arriving later cannot change
/// it. Two signals of different kinds that both arrive before the first read give the later.
pub fn first_signal(number: &AtomicUsize, first: &OnceLock<i32>) -> Option<i32> {
    if let Some(kept) = first.get() {
        return Some(*kept);
    }
    let now = i32::try_from(number.load(Ordering::SeqCst))
        .ok()
        .filter(|n| *n != 0)?;
    Some(*first.get_or_init(|| now))
}

/// Ends the process as `signo` would have, with the default action for it (so a shell sees a
/// kill by that signal). Returns only when that is not possible; the caller then exits with
/// 128 + `signo`. Call it after the terminal has been put back.
pub fn end_by_signal(signo: i32) {
    signal_hook::low_level::emulate_default_handler(signo).ok();
}
