//! Tests that control chars in the label text are never drawn.

use super::*;

#[test]
fn a_control_char_leaves_the_cell_it_would_cover_alone() {
    let c = canvas(8, 4, |_, _| grey(80));
    let mut f = Frame::new(4, 1, glyph('.', RED, RED));
    let wide = TextCell {
        col: 0,
        row: 0,
        ch: '界',
        fg: WHITE,
        bold: false,
    };
    let nul = TextCell {
        col: 1,
        ch: '\0',
        ..wide
    };
    overlay_text(&mut f, &c, &[wide, nul], 1, 0, 0);
    assert_eq!(f.get(0, 0), Some(glyph('界', WHITE, grey(40))));
    assert_eq!(f.get(1, 0), Some(Cell::Covered));
}
