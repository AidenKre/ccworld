//! Tests for how much room the output buffer keeps between frames.

use super::{glyph, started};
use crate::kitty::room::{KEEP_BUF, give_back, is_full, trim};
use crate::{Cell, Frame, Rgb, Style, Terminal};

/// A frame of 200 x 100 cells whose every cell has a style of its own, so that drawing it
/// writes about 0.5 MB, with `shift` added to every red component.
fn busy(shift: u8) -> Frame {
    let mut f = Frame::new(200, 100, glyph(' '));
    for row in 0..100u16 {
        for col in 0..200u16 {
            let r = u8::try_from((col + row) % 100).unwrap().wrapping_add(shift);
            let style = Style {
                fg: Rgb::new(r, 3, 4),
                bg: Rgb::new(5, r, 7),
                bold: col % 2 == 0,
            };
            f.set(col, row, Cell::Glyph { ch: 'x', style });
        }
    }
    f
}

#[test]
fn a_full_draw_gives_back_all_of_its_room() {
    let (mut kitty, _out, _tx) = started();
    kitty.present(&busy(0)).unwrap();
    assert!(kitty.last_present().bytes > KEEP_BUF as u64);
    assert_eq!(kitty.buf.capacity(), 0);
}

#[test]
fn a_resize_is_a_full_draw_and_gives_its_room_back_too() {
    let (mut kitty, _out, _tx) = started();
    kitty.present(&Frame::new(3, 2, glyph('a'))).unwrap();
    kitty.present(&busy(0)).unwrap();
    assert_eq!(kitty.buf.capacity(), 0);
}

#[test]
fn a_big_tick_keeps_its_room_and_the_next_small_one_gives_it_back() {
    let (mut kitty, _out, _tx) = started();
    kitty.present(&busy(0)).unwrap();
    kitty.present(&busy(50)).unwrap();
    assert!(kitty.last_present().bytes > KEEP_BUF as u64);
    assert!(kitty.buf.capacity() > KEEP_BUF);
    let mut next = busy(50);
    next.set(0, 0, glyph('q'));
    kitty.present(&next).unwrap();
    assert!(kitty.last_present().bytes < 100);
    assert!(kitty.buf.capacity() <= KEEP_BUF);
}

#[test]
fn give_back_empties_a_buffer_after_a_full_draw_whatever_its_size() {
    let mut buf = Vec::with_capacity(10);
    give_back(&mut buf, true);
    assert_eq!(buf.capacity(), 0);
}

#[test]
fn give_back_leaves_the_room_up_to_the_keep_and_a_buffer_over_a_quarter_full() {
    let mut small: Vec<u8> = Vec::with_capacity(KEEP_BUF);
    give_back(&mut small, false);
    assert_eq!(small.capacity(), KEEP_BUF);
    let mut busy: Vec<u8> = Vec::with_capacity(KEEP_BUF * 4);
    busy.resize(KEEP_BUF, 0);
    give_back(&mut busy, false);
    assert_eq!(busy.capacity(), KEEP_BUF * 4);
}

#[test]
fn give_back_shrinks_to_twice_the_bytes_or_the_keep_whichever_is_more() {
    let mut buf: Vec<u8> = Vec::with_capacity(KEEP_BUF * 8);
    buf.resize(KEEP_BUF / 8, 0);
    give_back(&mut buf, false);
    assert_eq!(buf.capacity(), KEEP_BUF);
    let mut buf: Vec<u8> = Vec::with_capacity(KEEP_BUF * 8);
    buf.resize(KEEP_BUF * 3 / 2 - 1, 0);
    give_back(&mut buf, false);
    assert_eq!(buf.capacity(), KEEP_BUF * 3 - 2);
}

#[test]
fn a_draw_is_full_without_a_shown_frame_or_over_one_of_another_size() {
    let (a, b) = (Frame::new(3, 2, glyph('a')), Frame::new(2, 3, glyph('a')));
    assert!(is_full(None, &a));
    assert!(is_full(Some(&b), &a));
    assert!(is_full(Some(&Frame::new(4, 2, glyph('a'))), &a));
    assert!(is_full(Some(&Frame::new(3, 3, glyph('a'))), &a));
    assert!(!is_full(Some(&a.clone()), &a));
}

#[test]
fn trim_empties_a_buffer_for_a_full_draw_and_keeps_it_for_the_same_size() {
    let a = Frame::new(3, 2, glyph('a'));
    let mut buf: Vec<u8> = Vec::with_capacity(10);
    trim(&mut buf, Some(&a), &a);
    assert_eq!(buf.capacity(), 10);
    trim(&mut buf, None, &a);
    assert_eq!(buf.capacity(), 0);
}
