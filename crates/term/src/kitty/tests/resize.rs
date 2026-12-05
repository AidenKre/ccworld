//! Tests for what a decoded resize does to the next presented frame.

use super::{bytes, glyph, started};
use crate::diff::diff;
use crate::{Caps, Frame, Terminal};
use std::time::Duration;

#[test]
fn a_resize_that_ends_at_the_old_size_makes_the_next_present_repaint_everything() {
    let (mut kitty, out, tx) = started();
    let frame = Frame::new(4, 2, glyph('~'));
    kitty.present(&frame).unwrap();
    // Real kitty blanks or crops the screen on a size change, even when the size comes back.
    bytes(&tx, b"\x1b[48;40;80;800;400t\x1b[48;40;80;800;400t");
    bytes(&tx, b"\x1b[48;30;60;600;300t\x1b[48;40;80;800;400t");
    assert_eq!(kitty.poll_input(Duration::from_millis(200)).len(), 4);
    out.bytes.lock().unwrap().clear();
    kitty.present(&frame).unwrap();
    let mut want = Vec::new();
    diff(None, &frame, Caps { text_scale: true }, &mut want);
    assert_eq!(out.bytes(), want);
}
