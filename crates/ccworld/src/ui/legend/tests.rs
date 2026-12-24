//! Tests for the legend box.

use ccworld_term::{Cell, Frame, Key, Rgb, Style};

use super::*;

/// A frame of spaces.
fn blank(cols: u16, rows: u16) -> Frame {
    let style = Style {
        fg: Rgb::new(0, 0, 0),
        bg: Rgb::new(0, 0, 0),
        bold: false,
    };
    Frame::new(cols, rows, Cell::Glyph { ch: ' ', style })
}

/// The frame's text, a line a row.
fn text(frame: &Frame) -> String {
    let row = |r| {
        (0..frame.cols())
            .filter_map(|c| match frame.get(c, r) {
                Some(Cell::Glyph { ch, .. }) => Some(ch),
                _ => None,
            })
            .collect::<String>()
    };
    (0..frame.rows()).map(row).collect::<Vec<_>>().join("\n")
}

#[test]
fn the_box_fits_the_smallest_window_and_lists_every_sign_and_key() {
    let mut frame = blank(136, 40);
    let (x, y, w, h) = draw(&mut frame).unwrap();
    assert!(x + w <= 136 && y + h <= 40, "{x} {y} {w} {h}");
    let shown = text(&frame);
    for (sign, meaning) in SIGNS {
        assert!(shown.contains(sign) && shown.contains(meaning), "{sign}");
    }
    for b in &BINDINGS {
        assert!(
            shown.contains(b.keys) && shown.contains(b.does),
            "{}",
            b.keys
        );
    }
    assert!(shown.contains(KEYS));
}

#[test]
fn a_frame_that_cannot_hold_the_box_gets_none_of_it() {
    assert_eq!(draw(&mut blank(99, 40)), None);
    assert_eq!(draw(&mut blank(136, 30)), None);
}

#[test]
fn escape_q_and_the_question_mark_close_it() {
    assert!(
        [Key::Esc, Key::Char('q'), Key::Char('?')]
            .into_iter()
            .all(closes)
    );
    assert!(
        ![Key::Char('n'), Key::Enter, Key::Tab]
            .into_iter()
            .any(closes)
    );
}
