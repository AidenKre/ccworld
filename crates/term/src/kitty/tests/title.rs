//! Tests for the window title: written when it changes, saved before and put back after.

use super::stalled::{LIMIT, started_gated};
use super::{Out, started};
use crate::Terminal;
use crate::testutil::Screen;

const FIRST: &[u8] = b"\x1b[22;2t\x1b]2;ccworld\x07";

fn since(out: &Out, from: usize) -> Vec<u8> {
    out.bytes()[from..].to_vec()
}

#[test]
fn a_title_is_written_when_it_changes_and_the_first_saves_the_one_before() {
    let (mut kitty, out, _tx) = started();
    let start = out.len();
    kitty.set_title("ccworld");
    assert_eq!(since(&out, start), FIRST);
    let after = out.len();
    kitty.set_title("ccworld");
    assert_eq!(out.len(), after, "unchanged, so not written again");
    kitty.set_title("1 needs you: api");
    assert_eq!(since(&out, after), b"\x1b]2;1 needs you: api\x07");
}

#[test]
fn control_characters_of_a_title_never_reach_the_terminal_raw() {
    let (mut kitty, out, _tx) = started();
    let start = out.len();
    kitty.set_title("a\x07b\x1b]52;c\u{9b}d");
    let want = "\x1b[22;2t\x1b]2;a\u{fffd}b\u{fffd}]52;c\u{fffd}d\x07";
    assert_eq!(since(&out, start), want.as_bytes());
}

#[test]
fn a_drop_puts_the_title_back_only_when_one_was_set() {
    let restore = b"\x1b[23;2t";
    let has = |bytes: &[u8]| bytes.windows(restore.len()).any(|w| w == restore);
    let (kitty, out, _tx) = started();
    drop(kitty);
    assert!(!has(&out.bytes()));

    let (mut kitty, out, _tx) = started();
    kitty.set_title("ccworld");
    drop(kitty);
    assert!(has(&out.bytes()));
    let mut screen = Screen::new(80, 24);
    screen.play(&out.bytes());
    assert_eq!(screen.window_title(), None, "as before ccworld");
}

#[test]
fn a_title_the_terminal_did_not_take_is_written_by_a_later_call() {
    let (mut kitty, out, _tx) = started();
    out.fail.store(true, std::sync::atomic::Ordering::Relaxed);
    kitty.set_title("ccworld");
    out.fail.store(false, std::sync::atomic::Ordering::Relaxed);
    let start = out.len();
    kitty.set_title("ccworld");
    assert_eq!(since(&out, start), FIRST);
}

#[test]
fn nothing_of_a_title_is_written_or_queued_while_the_terminal_does_not_read() {
    let (mut kitty, gate, _stty, _tx) = started_gated();
    gate.shut();
    kitty.set_title("1 needs you: api");
    let begun = std::time::Instant::now();
    kitty.set_title("2 need you: api, web");
    assert!(begun.elapsed() < LIMIT);
    gate.open();
    // The first was under way and arrives; the second was refused, not queued.
    let first = gate.bytes_of("\x1b[22;2t\x1b]2;1 needs you: api\x07".len());
    assert!(first.ends_with(b"1 needs you: api\x07"), "{first:?}");
}
