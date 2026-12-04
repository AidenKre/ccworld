//! Tests for the termination signals: the flag they set and the terminal still being put back.

use super::{Out, SAVED, Stty, parts, scaled_replies};
use crate::Terminal;
use crate::kitty::Kitty;
use crate::textsize::PROBE;
use crate::tty::{ENTER, LEAVE};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[test]
fn termination_signals_set_the_flag_and_nothing_else() {
    use signal_hook::consts::{SIGHUP, SIGQUIT, SIGTERM};
    let flag = Arc::new(AtomicBool::new(false));
    crate::kitty::register_signals(&flag).unwrap();
    assert!(!flag.load(Ordering::SeqCst));
    // Raised on this process only; the handler registered above keeps it alive.
    for signal in [SIGTERM, SIGHUP, SIGQUIT] {
        flag.store(false, Ordering::SeqCst);
        signal_hook::low_level::raise(signal).unwrap();
        assert!(flag.load(Ordering::SeqCst), "signal {signal}");
    }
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

#[test]
fn stdout_parts_arrive_with_the_signals_registered() {
    let (_tx, incoming) = std::sync::mpsc::channel();
    let parts = crate::kitty::Parts::stdout(incoming, Box::new(Stty::new())).unwrap();
    assert!(!parts.signalled.load(Ordering::SeqCst));
    signal_hook::low_level::raise(signal_hook::consts::SIGTERM).unwrap();
    assert!(parts.signalled.load(Ordering::SeqCst));
}
