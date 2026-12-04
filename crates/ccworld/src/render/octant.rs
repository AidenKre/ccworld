//! Packs pixels into octant glyphs in the cells of a `Frame`, and lays label text over them.
//!
//! A cell shows 2 x 4 pixels in two colours: pixel i of cell (c, r) is at
//! (2c + i % 2, 4r + i / 2) and is bit i of the cell's pattern. Label text sits on a grid `k`
//! times coarser than the cells, each char enlarged to `k` x `k` cells over the picture under
//! it, averaged and darkened by half. Integers only (ADR 0003).
//!
//! Must not know: escape sequences, sessions, what the text says.

mod tables;
#[cfg(test)]
mod tests;

use ccworld_term::{Cell, Frame, Rgb, Style};

use crate::text;
use crate::world::canvas::Canvas;

/// Pixels across one cell.
const PW: i32 = 2;
/// Pixels down one cell.
const PH: i32 = 4;
/// Rounds of regrouping in `two_colours`; the groups of a 2 x 4 cell rarely move after two.
const ROUNDS: usize = 3;

/// One char of label text at (`col`, `row`) on the label grid, which is `k` times coarser
/// than the cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextCell {
    /// Column on the label grid.
    pub col: u16,
    /// Row on the label grid.
    pub row: u16,
    /// The char, already cleaned.
    pub ch: char,
    /// Its colour.
    pub fg: Rgb,
    /// Whether it is bold.
    pub bold: bool,
}

/// The glyph that draws `pattern`, and whether fg and bg must be exchanged: with `true` the
/// glyph's foreground draws the complement of `pattern`. Every pattern gets its own pair.
pub fn octant_char(pattern: u8) -> (char, bool) {
    (
        tables::GLYPHS[usize::from(pattern)],
        tables::SWAPPED.contains(&pattern),
    )
}

/// Splits a cell's 8 pixels into two colour groups: (pattern, fg, bg), where bit i of the
/// pattern is set when pixel i belongs to fg, the group of the pixel farthest from the darkest
/// one, and each colour is its group's rounded mean. A cell of one colour gives (0, c, c).
pub fn two_colours(px: &[Rgb; 8]) -> (u8, Rgb, Rgb) {
    let mut lo = px
        .iter()
        .copied()
        .min_by_key(|&p| luma(p))
        .unwrap_or_default();
    let mut hi = px
        .iter()
        .copied()
        .max_by_key(|&p| dist(p, lo))
        .unwrap_or(lo);
    if hi == lo {
        return (0, lo, lo);
    }
    let mut bits = 0;
    for _ in 0..ROUNDS {
        let next = px
            .iter()
            .enumerate()
            .filter(|(_, p)| dist(**p, hi) < dist(**p, lo))
            .fold(0u8, |acc, (i, _)| acc | 1 << i);
        // The means depend only on the groups, so once they repeat every later round would too.
        if next == bits {
            break;
        }
        bits = next;
        hi = mean(px, bits, true);
        lo = mean(px, bits, false);
    }
    (bits, hi, lo)
}

/// Brightness in thousandths, with the Rec. 601 weights.
fn luma(c: Rgb) -> u32 {
    299 * u32::from(c.r) + 587 * u32::from(c.g) + 114 * u32::from(c.b)
}

/// Squared distance between two colours.
fn dist(a: Rgb, b: Rgb) -> u32 {
    let d = |x: u8, y: u8| u32::from(x.abs_diff(y)).pow(2);
    d(a.r, b.r) + d(a.g, b.g) + d(a.b, b.b)
}

/// The rounded mean of the pixels whose bit in `bits` is `set`; black when there are none.
fn mean(px: &[Rgb; 8], bits: u8, set: bool) -> Rgb {
    let mut n = 0u32;
    let mut sum = [0u32; 3];
    for (i, p) in px.iter().enumerate() {
        if (bits >> i & 1 == 1) == set {
            n += 1;
            sum[0] += u32::from(p.r);
            sum[1] += u32::from(p.g);
            sum[2] += u32::from(p.b);
        }
    }
    let ch = |s: u32| u8::try_from((s + n / 2) / n.max(1)).unwrap_or(u8::MAX);
    Rgb::new(ch(sum[0]), ch(sum[1]), ch(sum[2]))
}

/// Writes the canvas as `width / 2` x `height / 4` octant cells with its top-left cell at
/// (`col0`, `row0`). Pixels short of a whole cell and cells past the frame's edge are left out.
pub fn encode(canvas: &Canvas, frame: &mut Frame, col0: u16, row0: u16) {
    for r in 0..canvas.height() / PH {
        let Some(row) = place(row0, r, frame.rows()) else {
            break;
        };
        for c in 0..canvas.width() / PW {
            let Some(col) = place(col0, c, frame.cols()) else {
                break;
            };
            let px: [Rgb; 8] = std::array::from_fn(|i| {
                let i = i32::try_from(i).unwrap_or(0);
                canvas
                    .get(PW * c + i % PW, PH * r + i / PW)
                    .unwrap_or_default()
            });
            let (pattern, fg, bg) = two_colours(&px);
            let (ch, swap) = octant_char(pattern);
            let (fg, bg) = if swap { (bg, fg) } else { (fg, bg) };
            let style = Style {
                fg,
                bg,
                bold: false,
            };
            frame.set(col, row, Cell::Glyph { ch, style });
        }
    }
}

/// `origin + i` when it is below `limit`.
fn place(origin: u16, i: i32, limit: u16) -> Option<u16> {
    u16::try_from(i64::from(origin) + i64::from(i))
        .ok()
        .filter(|&v| v < limit)
}

/// The colour behind label cell (`col`, `row`) at scale `k`: the mean of the 2k x 4k pixels
/// under it, halved and rounded. Only pixels on the canvas count; black when none are. A `k`
/// of 0 counts as 1.
pub fn text_backing(canvas: &Canvas, col: u16, row: u16, k: u16) -> Rgb {
    let k = i64::from(k.max(1));
    let span = |start: i64, len: i64, size: i32| {
        let end = (start + len).min(i64::from(size));
        start.min(end)..end
    };
    let mut n = 0u64;
    let mut sum = [0u64; 3];
    let (w, h) = (k * i64::from(PW), k * i64::from(PH));
    for y in span(i64::from(row) * h, h, canvas.height()) {
        for x in span(i64::from(col) * w, w, canvas.width()) {
            let at = (i32::try_from(x), i32::try_from(y));
            if let (Ok(x), Ok(y)) = at
                && let Some(p) = canvas.get(x, y)
            {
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

/// Writes each text cell over the picture, on its `text_backing`. At `k` = 1 a narrow char is
/// a `Glyph` at (`col0 + col`, `row0 + row`); at `k` ≥ 2 it is enlarged with
/// `Frame::put_scaled` at (`col0 + col * k`, `row0 + row * k`). A wide char is never enlarged:
/// it is a `Glyph` with `Covered` to its right on a blank 2k x k block, and is left out when
/// it would start in the last column. `k` runs from 1 to `MAX_SCALE`; 0 counts as 1.
pub fn overlay_text(
    frame: &mut Frame,
    canvas: &Canvas,
    cells: &[TextCell],
    k: u16,
    col0: u16,
    row0: u16,
) {
    let k = k.max(1);
    for t in cells.iter().filter(|t| !t.ch.is_control()) {
        let at = |origin: u16, i: u16| {
            u16::try_from(u32::from(origin) + u32::from(i) * u32::from(k)).ok()
        };
        let (Some(col), Some(row)) = (at(col0, t.col), at(row0, t.row)) else {
            continue;
        };
        let style = Style {
            fg: t.fg,
            bg: text_backing(canvas, t.col, t.row, k),
            bold: t.bold,
        };
        if text::width(t.ch.encode_utf8(&mut [0; 4])) > 1 {
            put_wide(frame, (col, row), k, t.ch, style);
        } else if k == 1 {
            frame.set(col, row, Cell::Glyph { ch: t.ch, style });
        } else {
            let scale = u8::try_from(k).unwrap_or(u8::MAX);
            frame.put_scaled(col, row, t.ch, scale, style);
        }
    }
}

/// Draws wide `ch` unenlarged at `at`, with `Covered` to its right, on a 2k x k block of
/// blank cells in `style.bg`; nothing when `at` is in the last column.
fn put_wide(frame: &mut Frame, at: (u16, u16), k: u16, ch: char, style: Style) {
    let (col, row) = at;
    if u32::from(col) + 1 >= u32::from(frame.cols()) {
        return;
    }
    let blank = Cell::Glyph {
        ch: ' ',
        style: Style {
            fg: style.bg,
            ..style
        },
    };
    for r in row..row.saturating_add(k) {
        for c in col..col.saturating_add(k.saturating_mul(2)) {
            frame.set(c, r, blank);
        }
    }
    frame.set(col, row, Cell::Glyph { ch, style });
    frame.set(col + 1, row, Cell::Covered);
}
