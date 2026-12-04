//! Tests for the termination signals: the flag they set and the terminal still being put back.

use super::{Out, SAVED, Stty, parts, scaled_replies};
use crate::Terminal;
use crate::kitty::{Kitty, Parts, register_signals};
use crate::textsize::PROBE;
use crate::tty::{ENTER, LEAVE};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

mod tests;

fn clear(flags: &[Arc<AtomicBool>]) {
    for f in flags {
        f.store(false, Ordering::SeqCst);
    }
}

/// One test raises every signal: handlers are process-wide, so a second test raising in
/// parallel would reach the first one's flags, and a second signal while a flag is set ends
/// the process. Every flag is therefore cleared before each raise.
#[test]
fn termination_signals_set_every_registered_flag_and_nothing_else() {
    use signal_hook::consts::{SIGHUP, SIGQUIT, SIGTERM};
    let flag = Arc::new(AtomicBool::new(false));
    register_signals(&flag).unwrap();
    let (_tx, incoming) = std::sync::mpsc::channel();
    let from_open = Parts::stdout(incoming, Box::new(Stty::new()))
        .unwrap()
        .signalled;
    let flags = [flag, from_open];
    assert!(flags.iter().all(|f| !f.load(Ordering::SeqCst)));
    // Raised on this process only; the handlers registered above keep it alive.
    for signal in [SIGTERM, SIGHUP, SIGQUIT] {
        clear(&flags);
        signal_hook::low_level::raise(signal).unwrap();
        assert!(
            flags.iter().all(|f| f.load(Ordering::SeqCst)),
            "signal {signal}"
        );
    }
    clear(&flags);
}

#[test]
fn signalled_follows_the_flag_and_the_terminal_is_still_put_back() {
    let (out, stty) = (Out::default(), Stty::new());
    let (parts, tx) = parts(&out, &stty);
    let flag = Arc::clone(&parts.signalled);
    scaled_replies(&tx);
    let kitty = Kitty::start(parts).unwrap();
    assert!(!kitty.signalled());
    flag.store(true, Ordering::SeqCst);
    assert!(kitty.signalled());
    drop(kitty);
    assert_eq!(out.bytes(), [ENTER, PROBE, LEAVE].concat());
    assert_eq!(stty.calls().last().map(String::as_str), Some(SAVED));
}
