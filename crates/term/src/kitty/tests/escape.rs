//! Tests for telling a lone Escape from the start of a sequence by the time each chunk was
//! read, when chunks wait in the channel across a slow tick. The read times are given by the
//! test, so no sleep decides the outcome.

use super::started;
use crate::kitty::Incoming;
use crate::{Input, Key, Terminal};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

/// Queues `b` as read at `at`.
fn read_at(tx: &Sender<Incoming>, b: &[u8], at: Instant) {
    tx.send(Incoming::Bytes(b.to_vec(), at)).unwrap();
}

#[test]
fn an_escape_read_well_before_the_next_key_is_esc_even_when_both_wait_in_the_queue() {
    let (mut kitty, _out, tx) = started();
    let read = Instant::now();
    read_at(&tx, b"\x1b", read);
    read_at(&tx, b"j", read + Duration::from_millis(80));
    assert_eq!(
        kitty.poll_input(Duration::from_secs(1)),
        [Input::Key(Key::Esc), Input::Key(Key::Char('j'))]
    );
}

#[test]
fn an_escape_read_at_exactly_the_idle_wait_before_the_next_key_is_esc() {
    let (mut kitty, _out, tx) = started();
    let read = Instant::now();
    read_at(&tx, b"\x1b", read);
    read_at(&tx, b"j", read + Duration::from_millis(50));
    assert_eq!(
        kitty.poll_input(Duration::from_secs(1)),
        [Input::Key(Key::Esc), Input::Key(Key::Char('j'))]
    );
}

#[test]
fn an_escape_read_just_inside_the_idle_wait_before_a_key_stays_alt_key() {
    let (mut kitty, _out, tx) = started();
    let read = Instant::now();
    read_at(&tx, b"\x1b", read);
    read_at(&tx, b"j", read + Duration::from_millis(49));
    assert_eq!(kitty.poll_input(Duration::from_millis(200)), Vec::new());
}

#[test]
fn an_escape_read_10_ms_before_a_key_stays_alt_key_and_is_dropped() {
    let (mut kitty, _out, tx) = started();
    let read = Instant::now();
    read_at(&tx, b"\x1b", read);
    read_at(&tx, b"j", read + Duration::from_millis(10));
    assert_eq!(kitty.poll_input(Duration::from_millis(200)), Vec::new());
    read_at(&tx, b"k", Instant::now());
    assert_eq!(
        kitty.poll_input(Duration::from_secs(1)),
        [Input::Key(Key::Char('k'))]
    );
}

#[test]
fn an_arrow_split_over_two_close_reads_is_one_key() {
    let (mut kitty, _out, tx) = started();
    let read = Instant::now();
    read_at(&tx, b"\x1b", read);
    read_at(&tx, b"[", read + Duration::from_millis(5));
    read_at(&tx, b"A", read + Duration::from_millis(10));
    assert_eq!(
        kitty.poll_input(Duration::from_secs(1)),
        [Input::Key(Key::Up)]
    );
}

#[test]
fn the_idle_wait_counts_from_when_the_last_chunk_was_read() {
    let (mut kitty, _out, tx) = started();
    // Read 40 ms ago and only taken now: the 50 ms wait has 10 ms left, not 50.
    let Some(read) = Instant::now().checked_sub(Duration::from_millis(40)) else {
        return;
    };
    read_at(&tx, b"\x1b", read);
    assert_eq!(
        kitty.poll_input(Duration::from_millis(30)),
        [Input::Key(Key::Esc)]
    );
}
