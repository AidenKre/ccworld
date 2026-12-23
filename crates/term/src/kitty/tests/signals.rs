//! Tests for the termination signals: the flag and the terminal still being put back. The test
//! runner never registers a handler or raises a signal; `tests` signals a child process.

use super::{Out, SAVED, Stty, parts, scaled_replies};
use crate::Terminal;
use crate::graphics::QUERY;
use crate::kitty::Kitty;
use crate::textsize::PROBE;
use crate::tty::{ENTER, LEAVE, MARK, UNMARK};
use std::sync::Arc;
use std::sync::atomic::Ordering;

mod tests;

#[test]
fn signalled_keeps_the_first_number_it_read_and_the_terminal_is_still_put_back() {
    let (out, stty) = (Out::default(), Stty::new());
    let (parts, tx) = parts(&out, &stty);
    let flag = Arc::clone(&parts.signalled);
    scaled_replies(&tx);
    let kitty = Kitty::start(parts).unwrap();
    assert_eq!(kitty.signalled(), None);
    flag.store(15, Ordering::SeqCst);
    assert_eq!(kitty.signalled(), Some(15));
    // A SIGHUP after the SIGTERM stores its own number over the first.
    flag.store(1, Ordering::SeqCst);
    assert_eq!(kitty.signalled(), Some(15));
    drop(kitty);
    assert_eq!(
        out.bytes(),
        [ENTER, MARK, QUERY, PROBE, LEAVE, UNMARK].concat()
    );
    assert_eq!(stty.calls().last().map(String::as_str), Some(SAVED));
}
