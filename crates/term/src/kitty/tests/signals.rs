//! Tests for the termination signals: the flag and the terminal still being put back. The test
//! runner never registers a handler or raises a signal; `tests` signals a child process.

use super::{Out, SAVED, Stty, parts, scaled_replies};
use crate::Terminal;
use crate::kitty::Kitty;
use crate::textsize::PROBE;
use crate::tty::{ENTER, LEAVE};
use std::sync::Arc;
use std::sync::atomic::Ordering;

mod tests;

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
