//! Tests that reading shaded pixels gives the same cells as blending them onto the canvas.
//! Must not know what the interface writes on the shaded rows.

use super::*;

const SHADE: Rgb = Rgb::new(8, 10, 16);
const BANDS: (u16, u16) = (1, 3);
const OPACITY: (u16, u16) = (184, 220);

fn painted(canvas: &Canvas) -> Canvas {
    let mut painted = canvas.clone();
    painted.rect((0, 0), (15, 3), SHADE, OPACITY.0);
    painted.rect((0, 12), (15, 15), SHADE, OPACITY.1);
    painted
}

fn blank() -> Frame {
    Frame::new(8, 4, Cell::Covered)
}

#[test]
fn sampled_shades_match_a_painted_bar_before_and_after_a_flake_crosses() {
    let mut canvas = Canvas::new(16, 16);
    canvas.track();
    for (row, colour) in (0..16).zip((0..16).map(|step| Rgb::new(2 + step * 7, 71, 33))) {
        canvas.hline(0, 15, row, colour, 256);
    }
    canvas.rect((4, 0), (5, 3), BLACK, 256);
    canvas.set(4, 0, Rgb::new(24, 24, 24));
    let was = canvas.get(4, 3).unwrap();
    canvas.set(4, 3, WHITE);
    let mut sampled = Encoder::default();
    let mut reference = Encoder::default();
    let (mut actual, mut expected) = (blank(), blank());
    let shades = RowShades::new(BANDS, SHADE, OPACITY);
    sampled.encode_sampled(&mut canvas, &mut actual, None, Some(shades));
    reference.encode(&painted(&canvas), &mut expected, 0, 0);
    assert_eq!(actual, expected);
    assert_eq!(sampled.px, reference.px);

    canvas.set(4, 3, was);
    canvas.set(4, 4, WHITE);
    canvas.set(13, 14, RED);
    let touched = [(2, 0), (2, 1), (6, 3)];
    let put = |frame: &mut Frame, col, row, (ch, fg, bg)| {
        let style = Style {
            fg,
            bg,
            bold: false,
        };
        frame.set(col, row, Cell::Glyph { ch, style });
    };
    let painted = painted(&canvas);
    assert!(
        sampled.encode_sampled_cells(&canvas, &touched, Some(shades), |col, row, cell| {
            put(&mut actual, col, row, cell);
        })
    );
    assert!(
        reference.encode_cells(&painted, &touched, |col, row, cell| {
            put(&mut expected, col, row, cell);
        })
    );
    assert_eq!(actual, expected);
    assert_eq!(sampled.px, reference.px);

    let text = [0, 1, 3].map(|row| TextCell {
        col: 2,
        row,
        ch: 'x',
        fg: WHITE,
        bold: false,
    });
    overlay_sampled_text(&mut actual, &canvas, &text, Some(shades));
    overlay_text(&mut expected, &painted, &text);
    assert_eq!(actual, expected);
    assert!(matches!(
        actual.get(2, 0),
        Some(Cell::Glyph { style, .. }) if style.bg == Rgb::new(3, 4, 6)
    ));
}
