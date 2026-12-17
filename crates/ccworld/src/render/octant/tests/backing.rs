//! Tests that the whole-cell text backing equals the sum over clipped pixels it replaces.

use super::super::shades::Tint;
use super::*;

/// The backing as it was worked out for every cell: pixel by pixel, clipped to the canvas.
fn reference_backing(canvas: &Canvas, col: u16, row: u16, blend: impl Fn(Rgb) -> Rgb) -> Rgb {
    let span = |start: i64, len: i64, size: i32| {
        let end = (start + len).min(i64::from(size));
        start.min(end)..end
    };
    let mut n = 0u64;
    let mut sum = [0u64; 3];
    for y in span(i64::from(row) * 4, 4, canvas.height()) {
        for x in span(i64::from(col) * 2, 2, canvas.width()) {
            if let (Ok(x), Ok(y)) = (i32::try_from(x), i32::try_from(y))
                && let Some(p) = canvas.get(x, y)
            {
                let p = blend(p);
                n += 1;
                sum[0] += u64::from(p.r);
                sum[1] += u64::from(p.g);
                sum[2] += u64::from(p.b);
            }
        }
    }
    let ch = |s: u64| u8::try_from((s + n) / (2 * n).max(1)).unwrap_or(u8::MAX);
    Rgb::new(ch(sum[0]), ch(sum[1]), ch(sum[2]))
}

struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn byte(&mut self) -> u8 {
        self.next().to_le_bytes()[3]
    }

    fn rgb(&mut self) -> Rgb {
        Rgb::new(self.byte(), self.byte(), self.byte())
    }
}

/// Canvases of every small size with random pixels, plus ones of the extreme values.
fn canvases() -> Vec<Canvas> {
    let mut rng = Xorshift(0x9E37_79B9_7F4A_7C15);
    let mut out = Vec::new();
    for w in 1..=12 {
        for h in 1..=13 {
            out.push(canvas(w, h, |_, _| rng.rgb()));
            if w % 4 == 0 && h % 5 == 0 {
                out.push(canvas(w, h, |_, _| WHITE));
                out.push(canvas(w, h, |_, _| BLACK));
            }
        }
    }
    out
}

fn tint(colour: Rgb, alpha: u16) -> Tint {
    RowShades::new((0, 0), colour, (alpha, alpha))
        .at(0)
        .unwrap()
}

#[test]
fn backing_equals_the_clipped_sum_at_every_cell_in_and_past_the_canvas() {
    for c in canvases() {
        let (cols, rows) = (
            u16::try_from(c.width() / 2 + 3).unwrap(),
            u16::try_from(c.height() / 4 + 3).unwrap(),
        );
        let cells = (0..cols).flat_map(|col| (0..rows).map(move |row| (col, row)));
        for (col, row) in cells.chain([(u16::MAX, 0), (0, u16::MAX), (u16::MAX, u16::MAX)]) {
            let expected = reference_backing(&c, col, row, std::convert::identity);
            assert_eq!(
                text_backing(&c, col, row),
                expected,
                "{}x{} at {col},{row}",
                c.width(),
                c.height()
            );
        }
    }
}

#[test]
fn tinted_backing_equals_the_clipped_sum_for_every_alpha() {
    let colours = [Rgb::new(8, 10, 16), WHITE, BLACK, Rgb::new(255, 0, 129)];
    let all = canvases();
    for (i, c) in all.iter().enumerate().filter(|(i, _)| i % 3 == 0) {
        let colour = colours[i % colours.len()];
        for alpha in 0..=256 {
            let shade = tint(colour, alpha);
            let (cols, rows) = (c.width() / 2 + 2, c.height() / 4 + 2);
            for col in 0..u16::try_from(cols).unwrap() {
                for row in 0..u16::try_from(rows).unwrap() {
                    let expected = reference_backing(c, col, row, shade.blend());
                    assert_eq!(sampled_backing(c, col, row, shade.blend()), expected);
                }
            }
        }
    }
}

#[test]
fn each_pixel_of_a_whole_cell_counts_once_at_its_extremes() {
    let values = [0u8, 1, 2, 7, 8, 9, 127, 128, 254, 255];
    let mut rng = Xorshift(77);
    for at in 0..8 {
        for v in values {
            let c = canvas(6, 8, |x, y| {
                let (cx, cy) = (x - 2, y - 4);
                if (0..2).contains(&cx)
                    && (0..4).contains(&cy)
                    && usize::try_from(cx + 2 * cy).unwrap() == at
                {
                    Rgb::new(v, v, v)
                } else {
                    let r = rng.byte();
                    Rgb::new(r & 1, r & 1, r & 1)
                }
            });
            assert_eq!(
                text_backing(&c, 1, 1),
                reference_backing(&c, 1, 1, std::convert::identity)
            );
        }
    }
}

/// Text laid over the picture as it was, from the reference backing and the width of the
/// char's own string.
fn reference_overlay(
    frame: &mut Frame,
    canvas: &Canvas,
    cells: &[TextCell],
    shades: Option<RowShades>,
) {
    for t in cells.iter().filter(|t| !t.ch.is_control()) {
        let tint = shades.and_then(|bands| bands.at(usize::from(t.row)));
        let bg = match tint {
            Some(shade) => reference_backing(canvas, t.col, t.row, shade.blend()),
            None => reference_backing(canvas, t.col, t.row, std::convert::identity),
        };
        let style = Style {
            fg: t.fg,
            bg,
            bold: t.bold,
        };
        if text::width(t.ch.encode_utf8(&mut [0; 4])) > 1 {
            if u32::from(t.col) + 1 < u32::from(frame.cols()) {
                frame.set(t.col, t.row, Cell::Glyph { ch: t.ch, style });
                frame.set(t.col + 1, t.row, Cell::Covered);
            }
        } else {
            frame.set(t.col, t.row, Cell::Glyph { ch: t.ch, style });
        }
    }
}

#[test]
fn overlaid_text_equals_the_reference_frame_for_every_kind_of_char() {
    let mut rng = Xorshift(0xDEAD_BEEF_1234_5678);
    let chars = [
        'a', ' ', '日', '\n', '▀', '\u{1100}', '\u{10FF}', 'é', '\u{FFE6}',
    ];
    for round in 0..200u64 {
        let (cols, rows) = (
            2 + u16::try_from(round % 7).unwrap(),
            1 + u16::try_from(round % 5).unwrap(),
        );
        let (w, h) = (
            i32::from(cols) * 2 - i32::try_from(round % 2).unwrap(),
            i32::from(rows) * 4 - i32::try_from(round % 3).unwrap(),
        );
        let c = canvas(w, h, |_, _| rng.rgb());
        let text: Vec<TextCell> = (0..rows)
            .flat_map(|row| (0..cols).map(move |col| (col, row)))
            .map(|(col, row)| TextCell {
                col,
                row,
                ch: chars[usize::from(rng.byte()) % chars.len()],
                fg: rng.rgb(),
                bold: rng.byte() & 1 == 1,
            })
            .collect();
        let shades = (round % 2 == 0)
            .then(|| RowShades::new((1, rows), Rgb::new(8, 10, 16), (184, u16::from(rng.byte()))));
        let (mut actual, mut expected) = (
            Frame::new(cols, rows, Cell::Covered),
            Frame::new(cols, rows, Cell::Covered),
        );
        overlay_sampled_text(&mut actual, &c, &text, shades);
        reference_overlay(&mut expected, &c, &text, shades);
        assert_eq!(actual, expected, "round {round}");
    }
}
