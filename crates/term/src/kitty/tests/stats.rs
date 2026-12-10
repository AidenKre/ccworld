//! Tests for what `last_present` reports.

use super::{glyph, started};
use crate::diff::diff;
use crate::{Caps, Frame, PresentStats, Terminal};

#[test]
fn a_new_terminal_has_written_nothing() {
    let (kitty, _out, _tx) = started();
    assert_eq!(kitty.last_present(), PresentStats::default());
}

#[test]
fn last_present_counts_the_bytes_and_the_cells_of_the_diff() {
    let (mut kitty, out, _tx) = started();
    let first = Frame::new(4, 2, glyph('~'));
    kitty.present(&first).unwrap();
    let mut want = Vec::new();
    let cells = diff(None, &first, Caps { text_scale: true }, &mut want);
    assert_eq!(cells, 8);
    let stats = PresentStats {
        bytes: want.len() as u64,
        cells: 8,
    };
    assert_eq!(kitty.last_present(), stats);

    let mut next = first.clone();
    assert!(next.set(2, 1, glyph('A')));
    let before = out.len();
    kitty.present(&next).unwrap();
    let written = (out.len() - before) as u64;
    assert_eq!(
        kitty.last_present(),
        PresentStats {
            bytes: written,
            cells: 1
        }
    );
}

#[test]
fn an_unchanged_frame_writes_nothing_and_says_so() {
    let (mut kitty, _out, _tx) = started();
    let frame = Frame::new(4, 2, glyph('~'));
    kitty.present(&frame).unwrap();
    kitty.present(&frame).unwrap();
    assert_eq!(kitty.last_present(), PresentStats::default());
}
