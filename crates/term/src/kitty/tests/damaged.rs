//! Tests that a frame written into again is shown with the bytes a whole comparison gives, and
//! that the terminal's copy is kept to match.

use super::{bytes, glyph, started};
use crate::kitty::shown;
use crate::{Caps, Frame, Terminal};
use std::sync::atomic::Ordering;
use std::time::Duration;

const CAPS: Caps = Caps { text_scale: true };

/// Writes a few cells of `frame` that depend on `round`, some of which change nothing.
fn touch(frame: &mut Frame, round: u16) {
    for k in 0..=round % 5 {
        let col = (round * 7 + k * 13) % frame.cols();
        let row = (round * 3 + k) % frame.rows();
        let ch = char::from(b'a' + u8::try_from((round + k) % 4).unwrap());
        frame.set(col, row, glyph(ch));
    }
}

/// What `present` appended to `out` since `before`.
fn since(out: &super::Out, before: usize) -> Vec<u8> {
    out.bytes().get(before..).unwrap().to_vec()
}

#[test]
fn a_frame_written_into_again_writes_what_a_clone_of_it_does() {
    let (mut kept, out_kept, _tx) = started();
    let (mut cloned, out_cloned, _tx2) = started();
    let mut frame = Frame::new(70, 20, glyph(' '));
    for round in 0..60 {
        touch(&mut frame, round);
        let (a, b) = (out_kept.len(), out_cloned.len());
        kept.present(&frame).unwrap();
        cloned.present(&frame.clone()).unwrap();
        assert_eq!(since(&out_kept, a), since(&out_cloned, b), "round {round}");
        assert_eq!(kept.last_present(), cloned.last_present(), "round {round}");
        assert_eq!(kept.prev, cloned.prev, "round {round}");
    }
}

#[test]
fn the_first_frame_is_shown_whole_and_the_next_by_its_written_cells() {
    let mut prev = None;
    let mut frame = Frame::new(70, 20, glyph(' '));
    let mut buf = Vec::new();
    assert_eq!(
        shown::bytes(prev.as_ref(), &frame, CAPS, &mut buf),
        (1400, false)
    );
    shown::remember(&mut prev, &frame, false);
    assert_eq!(prev.as_ref(), Some(&frame));
    frame.set(3, 3, glyph('a'));
    buf.clear();
    assert_eq!(
        shown::bytes(prev.as_ref(), &frame, CAPS, &mut buf),
        (1, true)
    );
    shown::remember(&mut prev, &frame, true);
    assert_eq!(prev.as_ref(), Some(&frame));
    assert_eq!(frame.damaged_from(0), None);
    buf.clear();
    assert_eq!(
        shown::bytes(prev.as_ref(), &frame, CAPS, &mut buf),
        (0, true)
    );
    assert_eq!(buf, Vec::<u8>::new());
}

#[test]
fn a_frame_holding_kept_cells_is_still_shown_by_its_written_cells() {
    let mut prev = None;
    let mut frame = Frame::new(70, 20, glyph(' '));
    frame.set(4, 4, glyph('雪'));
    shown::remember(&mut prev, &frame, false);
    for (round, ch) in ['😀', 'a', '雪', '猫'].into_iter().enumerate() {
        frame.set(4, 4, glyph(ch));
        frame.set(30, 9, glyph('z'));
        let (mut want, mut got) = (Vec::new(), Vec::new());
        let cells = crate::diff::diff(prev.as_ref(), &frame, CAPS, &mut want);
        assert_eq!(
            shown::bytes(prev.as_ref(), &frame, CAPS, &mut got),
            (cells, true),
            "round {round}"
        );
        assert_eq!(got, want, "round {round}");
        shown::remember(&mut prev, &frame, true);
        assert_eq!(prev.as_ref(), Some(&frame), "round {round}");
        frame.set(30, 9, glyph(' '));
        shown::remember(&mut prev, &frame, true);
    }
}

#[test]
fn a_frame_the_copy_does_not_follow_is_compared_whole() {
    let mut frame = Frame::new(70, 20, glyph(' '));
    let mut prev = None;
    shown::remember(&mut prev, &frame, false);
    let mut other = frame.clone();
    other.set(1, 1, glyph('o'));
    let mut buf = Vec::new();
    assert_eq!(
        shown::bytes(prev.as_ref(), &other, CAPS, &mut buf),
        (1, false)
    );
    shown::remember(&mut prev, &other, false);
    assert_eq!(prev.as_ref(), Some(&other));
    frame.set(2, 2, glyph('f'));
    buf.clear();
    let (cells, by_damage) = shown::bytes(prev.as_ref(), &frame, CAPS, &mut buf);
    assert_eq!((cells, by_damage), (2, false));
    shown::remember(&mut prev, &frame, false);
    assert_eq!(prev.as_ref(), Some(&frame));
}

#[test]
fn a_resize_a_failed_write_and_a_panic_elsewhere_each_make_the_next_frame_whole() {
    let (mut kitty, out, tx) = started();
    let mut frame = Frame::new(70, 20, glyph(' '));
    kitty.present(&frame).unwrap();
    frame.set(1, 1, glyph('a'));
    let before = out.len();
    kitty.present(&frame).unwrap();
    assert_eq!(kitty.last_present().cells, 1);
    assert!(out.len() > before);

    bytes(&tx, b"\x1b[48;40;80;800;400t");
    assert_eq!(kitty.poll_input(Duration::from_millis(100)).len(), 1);
    frame.set(2, 2, glyph('b'));
    kitty.present(&frame).unwrap();
    assert_eq!(kitty.last_present().cells, 1400);

    frame.set(3, 3, glyph('c'));
    kitty.dirty.store(true, Ordering::SeqCst);
    kitty.present(&frame).unwrap();
    assert_eq!(kitty.last_present().cells, 1400);

    frame.set(4, 4, glyph('d'));
    out.fail.store(true, Ordering::Relaxed);
    assert!(kitty.present(&frame).is_err());
    out.fail.store(false, Ordering::Relaxed);
    frame.set(5, 5, glyph('e'));
    kitty.present(&frame).unwrap();
    assert_eq!(kitty.last_present().cells, 1400);
    frame.set(6, 6, glyph('f'));
    kitty.present(&frame).unwrap();
    assert_eq!(kitty.last_present().cells, 1);
}

#[test]
fn cells_shown_by_the_touched_list_are_not_shown_again_and_a_stranger_unsettles_the_copy() {
    let (mut kitty, out, _tx) = started();
    let mut frame = Frame::new(70, 20, glyph(' '));
    kitty.present(&frame).unwrap();
    frame.set(1, 1, glyph('a'));
    kitty.present_touched(&frame, &[(1, 1)]).unwrap();
    let before = out.len();
    frame.set(2, 2, glyph('b'));
    kitty.present(&frame).unwrap();
    assert_eq!(kitty.last_present().cells, 1);
    assert!(out.len() > before);

    let mut stranger = frame.clone();
    stranger.set(3, 3, glyph('c'));
    kitty.present_touched(&stranger, &[(3, 3)]).unwrap();
    assert_eq!(kitty.prev.as_ref(), Some(&stranger));
    frame.set(4, 4, glyph('d'));
    kitty.present(&frame).unwrap();
    assert_eq!(kitty.prev.as_ref(), Some(&frame));
    assert_eq!(kitty.last_present().cells, 2);
}
