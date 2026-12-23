//! Turns a `Frame` of text cells into pixels, so screens built from cells can go in the gallery.
//!
//! Must not know: escape sequences or how a real terminal draws; this is an approximation for
//! looking at layout and colour, not a font renderer.

use std::collections::HashMap;

use ccworld_term::{Cell, Frame, Sprite, Style};

use super::font::glyph;
use super::{Rgb, RgbFrame};
use crate::render::octant::octant_char;
use crate::ui::compose::Composer;

/// [`raster`] of the `frame` `composer` has just composed, with its pictures laid over the
/// cells as the terminal lays them.
pub(super) fn composed(
    composer: &mut Composer,
    frame: &Frame,
    cell_w: u16,
    cell_h: u16,
) -> RgbFrame {
    let mut out = raster(frame, cell_w, cell_h);
    for sprite in composer.sprites((cell_w, cell_h)) {
        overlay(&mut out, &sprite);
    }
    out
}

/// Blends the picture of `sprite` over `out`, leaving out what falls outside.
fn overlay(out: &mut RgbFrame, sprite: &Sprite) {
    let picture = &sprite.picture;
    let wide = i32::from(out.width);
    let lines = picture.rgba.chunks(usize::from(picture.width.max(1)) * 4);
    for (row, line) in (sprite.y..).zip(lines) {
        for (col, px) in (sprite.x..).zip(line.as_chunks::<4>().0) {
            let inside = (0..wide).contains(&col) && (0..i32::from(out.height)).contains(&row);
            let at = usize::try_from(row * wide + col).ok().filter(|_| inside);
            let Some(under) = at.and_then(|at| out.px.get_mut(at)) else {
                continue;
            };
            let mix = |over: u8, under: u8| {
                let a = u16::from(px[3]);
                let sum = u16::from(over) * a + u16::from(under) * (255 - a);
                u8::try_from((sum + 127) / 255).unwrap_or(u8::MAX)
            };
            *under = Rgb::new(
                mix(px[0], under.r),
                mix(px[1], under.g),
                mix(px[2], under.b),
            );
        }
    }
}

/// A glyph's width in pixels at scale 1.
const GLYPH_W: u16 = 5;
/// A glyph's height in pixels at scale 1.
const GLYPH_H: u16 = 7;

/// `frame` drawn with every cell `cell_w` x `cell_h` pixels. Each cell is filled with its
/// background, then a printable ASCII char is drawn in its foreground with a 5 x 7 bitmap
/// font, centred in the cell, an octant or block char as its 2 x 4 pixels, and `·`, `…` and `▏` from the font, and any other char as a filled foreground box of that glyph
/// area. A wide char's box runs over the `Covered` cell to its right; a `Scaled` char is drawn
/// at `scale` times the size over its whole block. `Covered` cells draw nothing themselves.
pub fn raster(frame: &Frame, cell_w: u16, cell_h: u16) -> RgbFrame {
    let width = frame.cols().saturating_mul(cell_w);
    let height = frame.rows().saturating_mul(cell_h);
    let mut canvas = Canvas {
        out: RgbFrame {
            width,
            height,
            px: vec![Rgb::default(); usize::from(width) * usize::from(height)],
        },
        cell_w,
        cell_h,
    };
    let shapes = octant_shapes();
    for row in 0..frame.rows() {
        for col in 0..frame.cols() {
            let (ch, style, span_cols, k) = match frame.get(col, row) {
                Some(Cell::Glyph { ch, style }) if shapes.contains_key(&ch) => {
                    canvas.pixels(col, row, shapes[&ch], style);
                    continue;
                }
                Some(Cell::Glyph { ch, style }) => {
                    let wide =
                        col + 1 < frame.cols() && frame.get(col + 1, row) == Some(Cell::Covered);
                    (ch, style, if wide { 2 } else { 1 }, 1)
                }
                Some(Cell::Scaled { ch, scale, style }) => {
                    let k = u16::from(scale.max(1));
                    (ch, style, k, k)
                }
                Some(Cell::Covered) | None => continue,
            };
            canvas.cell(col, row, ch, style, (span_cols, k));
        }
    }
    canvas.out
}

/// Which of its 2 x 4 pixels (bit i is pixel i, left to right then top to bottom) each octant
/// or block char lights, read back from the encoder's own table.
fn octant_shapes() -> HashMap<char, u8> {
    (0..=u8::MAX)
        .map(|pattern| {
            let (ch, swap) = octant_char(pattern);
            (ch, if swap { !pattern } else { pattern })
        })
        .collect()
}

/// The picture being drawn and the size of one cell in it.
struct Canvas {
    /// The pixels.
    out: RgbFrame,
    /// One cell's width in pixels.
    cell_w: u16,
    /// One cell's height in pixels.
    cell_h: u16,
}

impl Canvas {
    /// Draws the cell at (`col`, `row`) as 2 x 4 blocks: the lit ones in the foreground, the rest
    /// in the background.
    fn pixels(&mut self, col: u16, row: u16, lit: u8, style: Style) {
        let (cw, chh) = (u32::from(self.cell_w), u32::from(self.cell_h));
        let (x0, y0) = (u32::from(col) * cw, u32::from(row) * chh);
        for i in 0..8u32 {
            let (px, py) = (i % 2, i / 2);
            let colour = if lit >> i & 1 == 1 {
                style.fg
            } else {
                style.bg
            };
            let (xa, xb) = (x0 + px * cw / 2, x0 + (px + 1) * cw / 2);
            let (ya, yb) = (y0 + py * chh / 4, y0 + (py + 1) * chh / 4);
            self.fill((xa, ya), (xb - xa, yb - ya), colour);
        }
    }

    /// Fills a `size` rectangle with its top left at `origin` with `colour`, clipped to the
    /// picture.
    fn fill(&mut self, origin: (u32, u32), size: (u32, u32), colour: Rgb) {
        let (width, height) = (u32::from(self.out.width), u32::from(self.out.height));
        let right = (origin.0 + size.0).min(width);
        let to_index = |n: u32| usize::try_from(n).unwrap_or(usize::MAX);
        let rows = to_index((origin.1 + size.1).min(height).saturating_sub(origin.1));
        if width == 0 {
            return;
        }
        // Slice a row first, then the columns inside it, so no index can reach past one row.
        for row in self
            .out
            .px
            .chunks_mut(to_index(width))
            .skip(to_index(origin.1))
            .take(rows)
        {
            if let Some(span) = row.get_mut(to_index(origin.0)..to_index(right)) {
                span.fill(colour);
            }
        }
    }

    /// Draws `ch` into the block of `span_cols` x `k` cells at (`col`, `row`), its glyph `k`
    /// times the size.
    fn cell(&mut self, col: u16, row: u16, ch: char, style: Style, (span_cols, k): (u16, u16)) {
        let (cw, ch_px, k32) = (u32::from(self.cell_w), u32::from(self.cell_h), u32::from(k));
        let (x0, y0) = (u32::from(col) * cw, u32::from(row) * ch_px);
        let (block_w, block_h) = (u32::from(span_cols) * cw, k32 * ch_px);
        self.fill((x0, y0), (block_w, block_h), style.bg);
        // The glyph area is k-fold glyph size, plus the extra cells a wide char runs over.
        let area_w = u32::from(GLYPH_W) * k32 + u32::from(span_cols - k) * cw;
        let area_h = u32::from(GLYPH_H) * k32;
        let gx = x0 + block_w.saturating_sub(area_w) / 2;
        let gy = y0 + block_h.saturating_sub(area_h) / 2;
        let Some(columns) = glyph(ch) else {
            self.fill((gx, gy), (area_w, area_h), style.fg);
            return;
        };
        for (dx, bits) in (0_u32..).zip(columns) {
            for dy in 0..u32::from(GLYPH_H) {
                if bits >> dy & 1 == 1 {
                    self.fill((gx + dx * k32, gy + dy * k32), (k32, k32), style.fg);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use ccworld_term::{Cell, Frame, Style};

    use super::super::{Rgb, RgbFrame};
    use super::raster;

    fn style(fg: Rgb, bg: Rgb) -> Style {
        Style {
            fg,
            bg,
            bold: false,
        }
    }

    const FG: Rgb = Rgb::new(200, 100, 0);
    const BG: Rgb = Rgb::new(0, 0, 90);

    fn at(f: &RgbFrame, x: u16, y: u16) -> Rgb {
        f.px[usize::from(y) * usize::from(f.width) + usize::from(x)]
    }

    /// The pixels of the cell-sized box at (`x0`, `y0`), as '#' for `FG` and '.' for anything else.
    fn picture(f: &RgbFrame, (x0, y0): (u16, u16), (w, h): (u16, u16)) -> Vec<String> {
        (y0..y0 + h)
            .map(|y| {
                (x0..x0 + w)
                    .map(|x| if at(f, x, y) == FG { '#' } else { '.' })
                    .collect()
            })
            .collect()
    }

    fn canvas(w: u16, h: u16) -> super::Canvas {
        super::Canvas {
            out: RgbFrame {
                width: w,
                height: h,
                px: vec![BG; usize::from(w) * usize::from(h)],
            },
            cell_w: 1,
            cell_h: 1,
        }
    }

    fn rows(c: &super::Canvas) -> Vec<String> {
        let w = usize::from(c.out.width).max(1);
        c.out
            .px
            .chunks(w)
            .map(|r| r.iter().map(|p| if *p == FG { '#' } else { '.' }).collect())
            .collect()
    }

    #[test]
    fn fill_paints_exactly_the_rectangle_from_a_non_zero_origin() {
        let mut c = canvas(6, 5);
        c.fill((2, 1), (3, 2), FG);
        assert_eq!(rows(&c), ["......", "..###.", "..###.", "......", "......"]);
    }

    #[test]
    fn fill_clips_at_the_right_and_bottom_edges() {
        let mut c = canvas(6, 5);
        c.fill((4, 3), (9, 9), FG);
        assert_eq!(rows(&c), ["......", "......", "......", "....##", "....##"]);
        let mut off = canvas(6, 5);
        off.fill((6, 0), (2, 2), FG);
        off.fill((0, 5), (2, 2), FG);
        assert_eq!(rows(&off), ["......"; 5]);
    }

    #[test]
    fn fill_on_an_empty_canvas_does_nothing() {
        let mut c = canvas(0, 3);
        c.fill((0, 0), (4, 4), FG);
        assert_eq!(c.out.px.len(), 0);
    }

    #[test]
    fn raster_fills_backgrounds_and_draws_ascii_from_the_font() {
        let mut frame = Frame::new(
            2,
            1,
            Cell::Glyph {
                ch: ' ',
                style: style(FG, BG),
            },
        );
        frame.set(
            1,
            0,
            Cell::Glyph {
                ch: 'T',
                style: style(FG, BG),
            },
        );
        let out = raster(&frame, 7, 9);
        assert_eq!((out.width, out.height, out.px.len()), (14, 9, 14 * 9));
        assert!(
            out.px[..7].iter().all(|p| *p == BG),
            "the space is background only"
        );
        assert!((0..9).all(|y| at(&out, 0, y) == BG && at(&out, 6, y) == BG));
        let t = [
            ".......", ".#####.", "...#...", "...#...", "...#...", "...#...", "...#...", "...#...",
            ".......",
        ];
        assert_eq!(picture(&out, (7, 0), (7, 9)), t);
    }

    #[test]
    fn raster_draws_other_chars_as_a_box_and_a_wide_char_over_two_cells() {
        let mut frame = Frame::new(
            4,
            1,
            Cell::Glyph {
                ch: ' ',
                style: style(BG, BG),
            },
        );
        frame.set(
            0,
            0,
            Cell::Glyph {
                ch: '\u{1}',
                style: style(FG, BG),
            },
        );
        frame.set(
            1,
            0,
            Cell::Glyph {
                ch: '\u{8239}',
                style: style(FG, BG),
            },
        );
        frame.set(2, 0, Cell::Covered);
        let out = raster(&frame, 6, 8);
        let rows = picture(&out, (0, 0), (24, 8));
        // A 5 x 7 glyph area in a 6 x 8 cell sits at its top left; the wide one is 6 px wider.
        let boxed = "#####.###########.......";
        assert!(rows[..7].iter().all(|r| r == boxed), "{rows:#?}");
        assert_eq!(rows[7], "........................");
    }

    #[test]
    fn raster_draws_a_scaled_char_at_scale_over_its_block() {
        let mut frame = Frame::new(
            3,
            2,
            Cell::Glyph {
                ch: ' ',
                style: style(BG, BG),
            },
        );
        assert!(frame.put_scaled(0, 0, '|', 2, style(FG, BG)));
        let out = raster(&frame, 6, 8);
        let rows = picture(&out, (0, 0), (12, 16));
        assert_eq!(rows[0], "............");
        assert!(rows[1..15].iter().all(|r| r == ".....##....."), "{rows:#?}");
        assert_eq!(rows[15], "............");
        assert!(
            out.px[12..18].iter().all(|p| *p == BG),
            "the third column is its own cell"
        );
    }

    #[test]
    fn raster_draws_octant_and_block_chars_as_their_pixels() {
        let mut frame = Frame::new(
            3,
            1,
            Cell::Glyph {
                ch: ' ',
                style: style(BG, BG),
            },
        );
        // The upper-left quarter, the left half, and the right half drawn in the background
        // colour over the foreground.
        let chars = [
            ('\u{2598}', FG, BG),
            ('\u{258C}', FG, BG),
            ('\u{2590}', BG, FG),
        ];
        for (i, (ch, fg, bg)) in chars.into_iter().enumerate() {
            let cell = Cell::Glyph {
                ch,
                style: style(fg, bg),
            };
            frame.set(u16::try_from(i).unwrap_or(0), 0, cell);
        }
        let out = raster(&frame, 4, 8);
        let quarter = [
            "##..", "##..", "##..", "##..", "....", "....", "....", "....",
        ];
        assert_eq!(picture(&out, (0, 0), (4, 8)), quarter);
        assert_eq!(picture(&out, (4, 0), (4, 8)), ["##.."; 8]);
        assert_eq!(picture(&out, (8, 0), (4, 8)), ["##.."; 8]);
        assert_eq!(
            at(&out, 10, 3),
            BG,
            "the lit half is the foreground, here BG"
        );
    }

    #[test]
    fn raster_splits_an_odd_cell_into_pixels_that_stay_inside_it() {
        // The cells right of and below the full block draw nothing, so any pixel it spills shows.
        let mut frame = Frame::new(
            2,
            2,
            Cell::Glyph {
                ch: ' ',
                style: style(BG, BG),
            },
        );
        let full = Cell::Glyph {
            ch: '\u{2588}',
            style: style(FG, BG),
        };
        frame.set(0, 0, full);
        for (c, r) in [(1, 0), (0, 1), (1, 1)] {
            frame.set(c, r, Cell::Covered);
        }
        let out = raster(&frame, 5, 6);
        assert_eq!(picture(&out, (0, 0), (10, 12)), {
            let mut rows = vec!["#####.....".to_string(); 6];
            rows.extend(vec![".".repeat(10); 6]);
            rows
        });
    }

    #[test]
    fn raster_draws_a_swapped_octant_char_as_its_own_shape() {
        // The glyph of a swapped pattern is its complement's: here every pixel but the first.
        let (ch, swap) = crate::render::octant::octant_char(0b0000_0001);
        assert!(swap);
        let frame = Frame::new(
            1,
            1,
            Cell::Glyph {
                ch,
                style: style(FG, BG),
            },
        );
        assert_eq!(
            picture(&raster(&frame, 2, 4), (0, 0), (2, 4)),
            [".#", "##", "##", "##"]
        );
    }

    #[test]
    fn raster_clips_a_glyph_bigger_than_its_cell() {
        let frame = Frame::new(
            1,
            1,
            Cell::Glyph {
                ch: '#',
                style: style(FG, BG),
            },
        );
        let out = raster(&frame, 3, 4);
        assert_eq!(picture(&out, (0, 0), (3, 4)), [".#.", ".#.", "###", ".#."]);
    }

    #[test]
    fn raster_draws_the_ui_symbols_as_shapes_not_boxes() {
        let mut frame = Frame::new(
            3,
            1,
            Cell::Glyph {
                ch: ' ',
                style: style(BG, BG),
            },
        );
        for (i, ch) in ['\u{B7}', '\u{2026}', '\u{258F}'].into_iter().enumerate() {
            let cell = Cell::Glyph {
                ch,
                style: style(FG, BG),
            };
            frame.set(u16::try_from(i).unwrap_or(0), 0, cell);
        }
        let out = raster(&frame, 7, 9);
        let blank = ".......";
        let dot = [
            blank, blank, blank, blank, "..##...", "..##...", blank, blank, blank,
        ];
        let cut = [
            blank, blank, blank, blank, blank, blank, blank, ".#.#.#.", blank,
        ];
        let bar = [
            blank, ".#.....", ".#.....", ".#.....", ".#.....", ".#.....", ".#.....", ".#.....",
            blank,
        ];
        assert_eq!(picture(&out, (0, 0), (7, 9)), dot);
        assert_eq!(picture(&out, (7, 0), (7, 9)), cut);
        assert_eq!(picture(&out, (14, 0), (7, 9)), bar);
    }
}
