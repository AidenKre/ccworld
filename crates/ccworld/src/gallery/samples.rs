//! Two entries that exercise the gallery itself: a scrolling test pattern for the encoder and
//! a screen of text for `raster`.
//!
//! Must not know: anything of ccworld's own art or screens.

use ccworld_term::{Cell, Frame, Style};

use super::{Entry, Rgb, RgbFrame, raster};

/// The eight classic colour bars, left to right.
const BARS: [Rgb; 8] = [
    Rgb::new(255, 255, 255),
    Rgb::new(255, 255, 0),
    Rgb::new(0, 255, 255),
    Rgb::new(0, 255, 0),
    Rgb::new(255, 0, 255),
    Rgb::new(255, 0, 0),
    Rgb::new(0, 0, 255),
    Rgb::new(0, 0, 0),
];
/// Each bar's width in pixels; the pattern repeats every `BARS.len() * BAR_W` columns.
const BAR_W: usize = 3;
/// The pattern's height in pixels.
const PATTERN_H: u16 = 12;

/// The samples' entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "test-pattern",
            title: "Test pattern",
            what_it_shows: "Eight colour bars scrolling left one column per frame, a full \
                cycle of 24 frames. It shows the encoder and the page work.",
            check: &[
                "the bars are, left to right, white, yellow, cyan, green, magenta, red, blue \
                    and black",
                "the bars move left steadily, one step per frame, with no jump at the loop",
                "the colours are flat, with no dithering or speckle",
                "the animation loops forever",
            ],
            fps: 10,
            scale: 8,
            frames: test_pattern,
        },
        Entry {
            name: "text-raster",
            title: "Text raster",
            what_it_shows: "A small screen of text cells drawn by the gallery's raster, \
                including a wide CJK char, which it draws as a filled box.",
            check: &[
                "every letter, digit and punctuation mark is readable",
                "each line's background colour fills its whole row of cells",
                "the CJK char is a box two cells wide and the text after it is not shifted",
            ],
            fps: 1,
            scale: 2,
            frames: text_raster,
        },
    ]
}

/// One frame per column of the cycle, frame `i` shifted `i` columns left.
pub(super) fn test_pattern() -> Vec<RgbFrame> {
    let period = BARS.len() * BAR_W;
    let width = u16::try_from(period).unwrap_or(u16::MAX);
    (0..period)
        .map(|shift| {
            let row: Vec<Rgb> = (0..period)
                .map(|x| BARS[((x + shift) % period) / BAR_W])
                .collect();
            RgbFrame {
                width,
                height: PATTERN_H,
                px: row.repeat(usize::from(PATTERN_H)),
            }
        })
        .collect()
}

/// Writes `text` from (`col`, `row`); a non-ASCII char takes two cells, the second `Covered`.
fn put(frame: &mut Frame, (col, row): (u16, u16), text: &str, style: Style) {
    let mut col = col;
    for ch in text.chars() {
        frame.set(col, row, Cell::Glyph { ch, style });
        col += 1;
        if !ch.is_ascii() {
            frame.set(col, row, Cell::Covered);
            col += 1;
        }
    }
}

/// The text screen sample, one frame.
pub(super) fn text_raster() -> Vec<RgbFrame> {
    let style = |fg: Rgb, bg: Rgb| Style {
        fg,
        bg,
        bold: false,
    };
    let page = style(Rgb::new(220, 220, 220), Rgb::new(16, 24, 48));
    let mut frame = Frame::new(
        30,
        4,
        Cell::Glyph {
            ch: ' ',
            style: page,
        },
    );
    let bar = style(Rgb::new(16, 24, 48), Rgb::new(120, 200, 255));
    put(&mut frame, (0, 0), &" ".repeat(30), bar);
    put(&mut frame, (1, 0), "ccworld gallery", bar);
    put(&mut frame, (1, 1), "ABCDEFGHIJKLMNOPQRSTUVWXYZ", page);
    put(&mut frame, (1, 2), "abc xyz 0123456789 !?(){}~", page);
    let ship = style(Rgb::new(255, 200, 80), Rgb::new(40, 16, 16));
    put(&mut frame, (1, 3), "ship \u{8239} sails", ship);
    vec![raster(&frame, 6, 9)]
}

#[cfg(test)]
mod tests {
    use super::super::{Rgb, RgbFrame};
    use super::{test_pattern, text_raster};

    fn at(f: &RgbFrame, x: u16, y: u16) -> Rgb {
        f.px[usize::from(y) * usize::from(f.width) + usize::from(x)]
    }

    fn grey(i: u8) -> Rgb {
        Rgb::new(i, i, i)
    }

    #[test]
    fn the_test_pattern_scrolls_one_column_per_frame_through_a_full_cycle() {
        let frames = test_pattern();
        assert_eq!(frames.len(), 24);
        assert_eq!(at(&frames[0], 0, 0), grey(255));
        assert_eq!(at(&frames[0], 3, 0), Rgb::new(255, 255, 0));
        assert_eq!(at(&frames[0], 23, 11), grey(0));
        for (i, f) in frames.iter().enumerate() {
            let next = &frames[(i + 1) % 24];
            for y in 0..f.height {
                for x in 0..24 {
                    assert_eq!(
                        at(next, x, y),
                        at(f, (x + 1) % 24, y),
                        "frame {i} x {x} y {y}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_text_sample_draws_its_cjk_char_as_a_box() {
        let frames = text_raster();
        assert_eq!(frames.len(), 1);
        let f = &frames[0];
        assert_eq!((f.width, f.height), (180, 36));
        let ship = Rgb::new(255, 200, 80);
        // Row 3, the CJK char in cells 6 and 7 (x 36 to 47): an 11 px box, then background.
        let y = 3 * 9 + 4;
        assert!((36..47).all(|x| at(f, x, y) == ship));
        assert_eq!(at(f, 47, y), Rgb::new(40, 16, 16));
        assert_eq!(at(f, 48, y), Rgb::new(40, 16, 16), "the space after it");
        assert_eq!(
            at(f, 54, y),
            ship,
            "the left stroke of the s of sails, not shifted"
        );
    }
}
