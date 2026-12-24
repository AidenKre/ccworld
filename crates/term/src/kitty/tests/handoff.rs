//! Tests that a frame is handed to the writer thread and not waited for.

use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

use super::glyph;
use super::stalled::{
    LIMIT, frames, note, present_when_read, returns, shows, started_gated, until_written,
};
use crate::notify::notification_bytes;
use crate::{Frame, Terminal};

#[test]
fn a_frame_does_not_wait_for_a_write_and_the_terminal_still_counts_as_reading() {
    let (mut kitty, gate, _stty, _tx) = started_gated();
    let [a, b, c] = frames();
    // The first frame draws the whole screen.
    let first = Frame::new(4, 2, glyph('.'));
    kitty.present(&first).unwrap();
    until_written(&mut kitty);
    let start = gate.out.len();
    kitty.out.patient(LIMIT);
    gate.shut();
    let (held, skipped) = (a.clone(), b.clone());
    let mut kitty = returns(&gate, move || {
        kitty.present(&held).unwrap();
        assert!(kitty.keeping_up(), "the write is young");
        assert!(!kitty.ready(), "and under way");
        kitty.present(&skipped).unwrap();
        assert_eq!(kitty.last_present().bytes, 0);
        kitty
    });
    assert_eq!(gate.out.len(), start);
    gate.open();
    until_written(&mut kitty);
    kitty.present(&c).unwrap();
    let want = shows(&[&first, &a, &c]);
    assert_eq!(gate.bytes_of(want.len()), want);
}

#[test]
fn a_draw_of_the_whole_screen_waits_so_that_its_room_is_freed_at_once() {
    let (mut kitty, gate, _stty, _tx) = started_gated();
    let [a, ..] = frames();
    kitty.out.patient(LIMIT);
    gate.shut();
    let drawing = thread::spawn(move || {
        kitty.present(&a).unwrap();
        kitty
    });
    thread::sleep(Duration::from_millis(20));
    assert!(!drawing.is_finished());
    gate.open();
    let mut kitty = drawing.join().unwrap();
    assert!(kitty.ready(), "the write has ended");
    assert_eq!(kitty.buf.capacity(), 0);
}

#[test]
fn a_write_older_than_its_moment_means_the_terminal_is_not_reading() {
    let (mut kitty, gate, _stty, _tx) = started_gated();
    let [a, ..] = frames();
    gate.shut();
    let held = a.clone();
    let mut kitty = returns(&gate, move || {
        kitty.present(&held).unwrap();
        assert!(!kitty.keeping_up());
        assert!(!kitty.ready());
        kitty
    });
    gate.open();
    until_written(&mut kitty);
    assert!(kitty.keeping_up());
}

#[test]
fn the_buffer_of_a_late_write_comes_back_for_the_next_frame() {
    let (mut kitty, gate, _stty, _tx) = started_gated();
    let [a, ..] = frames();
    present_when_read(&mut kitty, &a);
    until_written(&mut kitty);
    let mut next = a.clone();
    assert!(next.set(0, 0, glyph('z')));
    gate.shut();
    let held = next.clone();
    let mut kitty = returns(&gate, move || {
        kitty.present(&held).unwrap();
        assert_eq!(kitty.buf.capacity(), 0, "it is with the writer");
        kitty
    });
    gate.open();
    until_written(&mut kitty);
    assert!(kitty.buf.capacity() >= usize::try_from(kitty.last_present().bytes).unwrap());
    assert!(kitty.buf.capacity() > 0);
}

#[test]
fn the_room_of_a_late_full_draw_is_given_back() {
    let (mut kitty, gate, _stty, _tx) = started_gated();
    gate.shut();
    let mut kitty = returns(&gate, move || {
        kitty.present(&Frame::new(40, 10, glyph('a'))).unwrap();
        kitty
    });
    gate.open();
    until_written(&mut kitty);
    assert_eq!(kitty.buf.capacity(), 0);
}

#[test]
fn a_failed_write_is_still_told_after_a_notification_that_went_through() {
    let (mut kitty, gate, _stty, _tx) = started_gated();
    let [a, b, _] = frames();
    gate.shut();
    let held = a.clone();
    let mut kitty = returns(&gate, move || {
        kitty.present(&held).unwrap();
        kitty
    });
    gate.out.fail.store(true, Ordering::Relaxed);
    gate.open();
    until_written(&mut kitty);
    gate.out.fail.store(false, Ordering::Relaxed);
    gate.shut();
    let mut kitty = returns(&gate, move || {
        kitty.notify(&note()).unwrap();
        kitty
    });
    gate.open();
    until_written(&mut kitty);
    assert_eq!(kitty.present(&b).unwrap_err().to_string(), "closed");
}

#[test]
fn a_notification_right_after_a_frame_waits_for_it_and_is_sent() {
    let (mut kitty, gate, _stty, _tx) = started_gated();
    let [a, b, _] = frames();
    // The first frame draws the whole screen.
    kitty.present(&a).unwrap();
    until_written(&mut kitty);
    kitty.out.patient(LIMIT);
    gate.shut();
    let held = b.clone();
    let mut kitty = returns(&gate, move || {
        kitty.present(&held).unwrap();
        kitty
    });
    let sending = thread::spawn(move || (kitty.notify(&note()).map_err(|e| e.kind()), kitty));
    // Time for the call to find the write still under way.
    thread::sleep(Duration::from_millis(20));
    gate.open();
    let (result, _kitty) = sending.join().unwrap();
    assert_eq!(result, Ok(()));
    let want = [shows(&[&a, &b]), notification_bytes(&note()).unwrap()].concat();
    assert_eq!(gate.bytes_of(want.len()), want);
}
