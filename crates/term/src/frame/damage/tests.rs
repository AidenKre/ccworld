//! Tests for the cells a frame marks as written, and for how a terminal's copy follows them.

use crate::frame::{Cell, Frame, Rgb, Style, glyph_code};

const S: Style = Style {
    fg: Rgb::new(1, 2, 3),
    bg: Rgb::new(4, 5, 6),
    bold: false,
};

fn glyph(ch: char) -> Cell {
    Cell::Glyph { ch, style: S }
}

/// A frame and the copy a terminal keeps of it, settled with each other.
fn shown(cols: u16, rows: u16) -> (Frame, Frame) {
    let frame = Frame::new(cols, rows, glyph(' '));
    let mut copy = frame.clone();
    frame.settle(&mut copy);
    (frame, copy)
}

/// Every marked cell, in order.
fn marked(f: &Frame) -> Vec<usize> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(i) = f.damaged_from(from) {
        found.push(i);
        from = i + 1;
    }
    found
}

#[test]
fn a_new_frame_has_no_cell_marked_and_follows_nothing() {
    let (frame, copy) = shown(5, 3);
    assert_eq!(marked(&frame), Vec::<usize>::new());
    assert!(frame.follows(&copy));
    let stranger = Frame::new(5, 3, glyph(' '));
    assert!(!stranger.follows(&copy));
    assert!(!stranger.follows(&stranger.clone()));
}

#[test]
fn a_write_marks_its_cell_only_when_the_cell_changes() {
    let (mut frame, _copy) = shown(100, 3);
    frame.set(4, 1, glyph(' '));
    assert_eq!(marked(&frame), Vec::<usize>::new());
    frame.set(4, 1, glyph('a'));
    frame.set(0, 0, glyph('b'));
    frame.set(99, 2, glyph('c'));
    assert_eq!(marked(&frame), [0, 104, 299]);
    frame.set(4, 1, glyph('a'));
    assert_eq!(marked(&frame), [0, 104, 299]);
    assert!(!frame.set(100, 0, glyph('z')));
    assert_eq!(marked(&frame), [0, 104, 299]);
}

#[test]
fn marked_cells_are_found_on_both_sides_of_every_word_boundary() {
    let (mut frame, _copy) = shown(130, 2);
    let at = [0usize, 63, 64, 65, 127, 128, 129, 130, 193, 259];
    for &i in &at {
        let (col, row) = (i % 130, i / 130);
        frame.set(
            u16::try_from(col).unwrap(),
            u16::try_from(row).unwrap(),
            glyph('x'),
        );
    }
    assert_eq!(marked(&frame), at);
    assert_eq!(frame.damaged_from(64), Some(64));
    assert_eq!(frame.damaged_from(66), Some(127));
    assert_eq!(frame.damaged_from(129), Some(129));
    assert_eq!(frame.damaged_from(260), None);
    assert_eq!(frame.damaged_from(5000), None);
}

#[test]
fn settling_unmarks_every_cell_and_keeps_the_pairing_through_later_writes() {
    let (mut frame, mut copy) = shown(70, 2);
    frame.set(69, 1, glyph('q'));
    assert_eq!(marked(&frame), [139]);
    frame.settle(&mut copy);
    assert_eq!(marked(&frame), Vec::<usize>::new());
    assert!(frame.follows(&copy));
    frame.set(0, 0, glyph('r'));
    assert!(frame.follows(&copy));
    assert_eq!(marked(&frame), [0]);
}

#[test]
fn a_clone_or_a_frame_overwritten_by_clone_from_follows_nothing_it_followed() {
    let (mut frame, copy) = shown(4, 2);
    assert!(!frame.clone().follows(&copy));
    let mut other = Frame::new(4, 2, glyph('o'));
    let mut taken = other.clone();
    other.settle(&mut taken);
    assert!(other.follows(&taken));
    other.clone_from(&frame);
    assert!(!other.follows(&taken));
    assert!(!other.follows(&copy));
    frame.clone_from(&other);
    assert!(!frame.follows(&copy));
}

#[test]
fn clone_from_a_frame_of_another_size_leaves_marks_for_its_own_size() {
    let mut target = Frame::new(2, 2, glyph(' '));
    let source = Frame::new(70, 3, glyph(' '));
    target.clone_from(&source);
    assert_eq!(marked(&target), Vec::<usize>::new());
    target.set(69, 2, glyph('x'));
    assert_eq!(marked(&target), [209]);
}

#[test]
fn a_copy_settled_with_another_frame_is_no_longer_followed_by_the_first() {
    let (frame, mut copy) = shown(3, 3);
    let other = Frame::new(3, 3, glyph('o'));
    other.settle(&mut copy);
    assert!(!frame.follows(&copy));
    assert!(other.follows(&copy));
    copy.unpair();
    assert!(!other.follows(&copy));
}

#[test]
fn copying_the_marked_cells_makes_the_copy_equal_the_frame() {
    let (mut frame, mut copy) = shown(70, 3);
    for (col, row, ch) in [(0, 0, 'a'), (63, 0, 'b'), (5, 1, 'c'), (69, 2, 'd')] {
        frame.set(col, row, glyph(ch));
    }
    assert_ne!(frame, copy);
    assert!(frame.copy_damaged_into(&mut copy));
    assert_eq!(frame, copy);
}

#[test]
fn nothing_is_copied_unless_the_copy_follows_the_frame() {
    let (mut frame, copy) = shown(4, 2);
    frame.set(1, 1, glyph('a'));
    let before = copy.clone();
    let mut stranger = before.clone();
    assert!(!frame.copy_damaged_into(&mut stranger));
    assert_eq!(stranger, before);
}

#[test]
fn cells_kept_elsewhere_are_copied_as_cells_whichever_side_holds_them() {
    let (mut frame, mut copy) = shown(70, 3);
    frame.set(2, 0, glyph('雪'));
    frame.set(65, 2, glyph('😀'));
    assert!(frame.copy_damaged_into(&mut copy));
    assert_eq!(frame, copy);
    assert!(copy.has_kept());
    frame.settle(&mut copy);
    // A kept cell goes back to a plain one, another stays kept as another char, and a plain
    // cell becomes kept in a copy that already holds some.
    frame.set(2, 0, glyph('a'));
    frame.set(65, 2, glyph('默'));
    frame.set(0, 1, glyph('猫'));
    assert!(frame.copy_damaged_into(&mut copy));
    assert_eq!(frame, copy);
    assert_eq!(copy.get(2, 0), Some(glyph('a')));
    assert_eq!(copy.get(65, 2), Some(glyph('默')));
    assert_eq!(copy.get(0, 1), Some(glyph('猫')));
    frame.settle(&mut copy);
    frame.set(65, 2, glyph('b'));
    frame.set(0, 1, glyph('c'));
    assert!(frame.copy_damaged_into(&mut copy));
    assert_eq!(frame, copy);
    assert!(!copy.has_kept());
}

#[test]
fn a_copy_that_keeps_cells_counts_them_so_that_it_can_be_copied_into_again() {
    let (mut frame, mut copy) = shown(9, 4);
    for round in 0..300u32 {
        let ch = if round % 3 == 0 { 'x' } else { '雪' };
        let col = u16::try_from(round % 9).unwrap_or(0);
        frame.set(col, u16::try_from(round % 4).unwrap_or(0), glyph(ch));
        assert!(frame.copy_damaged_into(&mut copy), "round {round}");
        frame.settle(&mut copy);
        assert_eq!(frame, copy, "round {round}");
        assert_eq!(frame.has_kept(), copy.has_kept(), "round {round}");
    }
}

#[test]
fn nothing_is_copied_when_either_frame_has_an_enlarged_character() {
    let (mut frame, mut copy) = shown(5, 4);
    frame.put_scaled(0, 0, 'a', 2, S);
    assert!(!frame.copy_damaged_into(&mut copy));
    let (mut frame, mut copy) = shown(5, 4);
    copy.put_scaled(0, 0, 'a', 2, S);
    frame.set(4, 3, glyph('z'));
    assert!(!frame.copy_damaged_into(&mut copy));
}

#[test]
fn a_run_of_glyphs_marks_the_cells_it_changed_and_no_others() {
    let (mut frame, _copy) = shown(9, 2);
    let run = [' ', 'a', ' ', 'b'].map(|ch| (ch, S));
    frame.set_glyphs(2, 1, run.into_iter());
    assert_eq!(marked(&frame), [12, 14]);
}

#[test]
fn a_run_of_glyphs_over_a_frame_with_kept_cells_marks_what_set_would() {
    let (mut frame, mut copy) = shown(9, 2);
    frame.set_glyphs(0, 0, [('雪', S), ('a', S)].into_iter());
    assert_eq!(marked(&frame), [0, 1]);
    frame.settle(&mut copy);
    frame.set_glyphs(0, 0, [('a', S), ('a', S)].into_iter());
    assert_eq!(marked(&frame), [0]);
}

#[test]
fn a_coded_run_marks_the_cells_it_changed_and_no_others() {
    let (mut frame, _copy) = shown(9, 2);
    let (space, a) = (glyph_code(' ').unwrap(), glyph_code('a').unwrap());
    let run = [space, a, space, a, a].map(|code| (code, S.fg, S.bg));
    frame.set_coded(3, 1, run.into_iter());
    assert_eq!(marked(&frame), [13, 15, 16]);
}

#[test]
fn a_coded_run_over_a_frame_with_kept_cells_marks_what_set_would() {
    let (mut frame, mut copy) = shown(9, 2);
    frame.set(1, 0, glyph('雪'));
    frame.settle(&mut copy);
    let (space, a) = (glyph_code(' ').unwrap(), glyph_code('a').unwrap());
    let run = [space, a, space, a, a].map(|code| (code, S.fg, S.bg));
    frame.set_coded(0, 0, run.into_iter());
    assert_eq!(marked(&frame), [1, 3, 4]);
}
