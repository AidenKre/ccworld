//! The label grid: one label per ship, placed so none overlap.
//!
//! Must not know: files, terminal bytes.

use super::text::{Seg, Tone};
use crate::text::width;

/// Columns of the label grid.
pub const COLS: u16 = 136;
/// Rows of the label grid: row 0 is the top bar, rows 37 to 39 the panel.
pub const ROWS: u16 = 40;
/// First row a ship label may use.
const FIRST_ROW: i32 = 1;
/// Last row a ship label may use.
const LAST_ROW: i32 = 36;
/// The marker stored in the cell a wide char covers.
pub const COVERED: char = '\0';

/// A grid of text cells laid over the picture. A wide char fills its own cell and puts
/// [`COVERED`] in the next one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextGrid {
    /// Columns.
    cols: u16,
    /// Rows.
    rows: u16,
    /// Row-major cells; `None` is empty.
    cells: Vec<Option<(char, Tone)>>,
}

/// Cells a char occupies, 1 or 2.
fn char_width(ch: char) -> u16 {
    if width(ch.encode_utf8(&mut [0; 4])) == 2 {
        2
    } else {
        1
    }
}

impl TextGrid {
    /// An empty grid.
    #[must_use]
    pub fn new(cols: u16, rows: u16) -> TextGrid {
        TextGrid {
            cols,
            rows,
            cells: vec![None; usize::from(cols) * usize::from(rows)],
        }
    }

    /// Columns.
    #[must_use]
    pub fn cols(&self) -> u16 {
        self.cols
    }

    /// Rows.
    #[must_use]
    pub fn rows(&self) -> u16 {
        self.rows
    }

    /// The index of a cell, or `None` outside the grid.
    fn index(&self, col: u16, row: u16) -> Option<usize> {
        (col < self.cols && row < self.rows)
            .then(|| usize::from(row) * usize::from(self.cols) + usize::from(col))
    }

    /// The char and tone at a cell; `None` when empty or outside the grid.
    #[must_use]
    pub fn get(&self, col: u16, row: u16) -> Option<(char, Tone)> {
        self.index(col, row).and_then(|i| self.cells[i])
    }

    /// Sets one cell, blanking the other half of any wide pair it breaks.
    fn set(&mut self, col: u16, row: u16, value: (char, Tone)) {
        let Some(i) = self.index(col, row) else {
            return;
        };
        let partner = match self.cells[i] {
            Some((COVERED, _)) => col.checked_sub(1),
            Some((c, _)) if char_width(c) == 2 => Some(col + 1),
            _ => None,
        };
        if let Some(j) = partner.and_then(|p| self.index(p, row)) {
            self.cells[j] = Some((' ', Tone::Text));
        }
        self.cells[i] = Some(value);
    }

    /// Writes the segments from (`col`, `row`) and returns the column after the last cell
    /// written. Clips at the right edge without splitting a wide char (a space is drawn when only
    /// half of one fits); a row outside the grid writes nothing.
    pub fn put(&mut self, col: u16, row: u16, segs: &[Seg]) -> u16 {
        let mut at = col;
        for (text, tone) in segs {
            for ch in text.chars() {
                let w = char_width(ch);
                if at >= self.cols {
                    return self.cols;
                }
                if at + w > self.cols {
                    self.set(at, row, (' ', *tone));
                    return self.cols;
                }
                self.set(at, row, (ch, *tone));
                if w == 2 {
                    self.set(at + 1, row, (COVERED, *tone));
                }
                at += w;
            }
        }
        at
    }

    /// True when `len` cells from (`col`, `row`) are all empty; cells past the right edge are
    /// ignored and a row outside the grid is never free.
    #[must_use]
    pub fn is_free(&self, col: u16, row: u16, len: u16) -> bool {
        row < self.rows
            && (col..col.saturating_add(len)).all(|c| c >= self.cols || self.get(c, row).is_none())
    }

    /// Every occupied cell as (col, row, char, tone), row by row. The cell a wide char covers
    /// is listed with the char [`COVERED`].
    #[must_use]
    pub fn cells(&self) -> Vec<(u16, u16, char, Tone)> {
        let mut out = Vec::new();
        for row in 0..self.rows {
            for col in 0..self.cols {
                if let Some((ch, tone)) = self.get(col, row) {
                    out.push((col, row, ch, tone));
                }
            }
        }
        out
    }
}

/// Where a ship sits in the picture, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LabelBox {
    /// Left edge of the hull.
    pub x0: i32,
    /// Top of the ship.
    pub top: i32,
    /// Right edge of the hull.
    pub x1: i32,
    /// Waterline row in pixels.
    pub waterline: i32,
    /// Put the label above the ship instead of below it.
    pub above: bool,
}

/// A cell index from a pixel-derived number: at least 0, at most `u16::MAX`.
fn to_u16(v: i32) -> u16 {
    u16::try_from(v.max(0)).unwrap_or(u16::MAX)
}

/// The column a label of `len` cells starts at beside its hull, and the row it would like.
fn anchor(b: &LabelBox, len: u16, cell: (i32, i32)) -> (u16, i32) {
    let max_col = (i32::from(COLS) - i32::from(len) - 1).max(0);
    let col = to_u16((b.x0 / cell.0).saturating_add(1).clamp(0, max_col));
    let base = if b.above {
        (b.top / cell.1).saturating_sub(1)
    } else {
        (b.waterline / cell.1).saturating_add(1)
    }
    .clamp(FIRST_ROW, LAST_ROW);
    (col, base)
}

/// Whether `len` cells from (`col`, `row`) cover no pixel of any box in `ships`.
fn clear_of(ships: &[LabelBox], (col, row): (u16, u16), len: u16, cell: (i32, i32)) -> bool {
    let x0 = i32::from(col) * cell.0;
    let x1 = (i32::from(col) + i32::from(len)) * cell.0 - 1;
    let y0 = i32::from(row) * cell.1;
    let y1 = y0 + cell.1 - 1;
    !ships
        .iter()
        .any(|s| x0 <= s.x1 && s.x0 <= x1 && y0 <= s.waterline && s.top <= y1)
}

/// The nearest row to the wished one where `segs` fits with an empty cell on each side and
/// covers none of the ships in `avoid`, as (col, row), or `None` when every row around is taken.
/// Within a row the label may start up to `slide` columns right or left of its usual one.
fn free_spot(
    grid: &TextGrid,
    b: &LabelBox,
    segs: &[Seg],
    cell: (i32, i32),
    (avoid, slide): (&[LabelBox], i32),
) -> Option<(u16, u16)> {
    let len = u16::try_from(segs.iter().map(|(t, _)| width(t)).sum::<usize>()).unwrap_or(u16::MAX);
    let (col, base) = anchor(b, len, cell);
    let max_col = (i32::from(COLS) - i32::from(len) - 1).max(0);
    let cols = move || {
        std::iter::once(0)
            .chain((1..=slide).flat_map(|d| [d, -d]))
            .map(move |d| to_u16((i32::from(col) + d).min(max_col)))
    };
    [0, 1, -1, 2, -2, 3, -3]
        .into_iter()
        .map(|d| base + d)
        .filter(|r| (FIRST_ROW..=LAST_ROW).contains(r))
        .map(to_u16)
        .flat_map(|r| cols().map(move |c| (c, r)))
        .find(|&(c, r)| {
            grid.is_free(c.saturating_sub(1), r, len.saturating_add(2))
                && clear_of(avoid, (c, r), len, cell)
        })
}

/// 0 for a label that ends in the alert tone (blocked), 1 for danger (error), 2 for the rest:
/// the order in which labels are placed after the kept one, so state text worth reading is
/// the last to be cut.
fn urgency(segs: &[Seg]) -> u8 {
    match segs.last().map(|(_, tone)| *tone) {
        Some(Tone::Alert) => 0,
        Some(Tone::Danger) => 1,
        _ => 2,
    }
}

/// Writes one label per box and returns where each went, in input order. A label goes beside
/// its hull with an empty cell on each side; when that is taken it tries the rows around,
/// nearest first. When none is free it shows only its first segment (the name), and when that
/// does not fit either it is left out (`None`). A row clear of every ship's box is preferred:
/// a label gives up all but its name before it covers a ship. One ending in the alert or danger
/// tone instead slides along its hull to stay clear, and covers a ship before it gives up what
/// it says. The `keep` label is placed first and is never left out; then labels ending in the
/// alert tone, then in danger (each from the middle of the screen outward), then the others in
/// input order. With no free row the kept one overwrites the one beside its hull.
pub fn place_labels(
    grid: &mut TextGrid,
    boxes: &[LabelBox],
    labels: &[Vec<Seg>],
    cell: (i32, i32),
    keep: Option<usize>,
) -> Vec<Option<(u16, u16)>> {
    let cell = (cell.0.max(1), cell.1.max(1));
    let n = boxes.len().min(labels.len());
    let mut out = vec![None; n];
    let first = keep.filter(|&k| k < n);
    let mut rest: Vec<usize> = (0..n).filter(|&i| Some(i) != first).collect();
    // Urgent labels slide, so those of one urgency go from the middle of the harbour outward:
    // each outer one then has open sea to slide into. Stable, so the rest keep input order.
    let from_middle = |b: &LabelBox| ((b.x0 + b.x1) / cell.0 - i32::from(COLS)).abs();
    rest.sort_by_key(|&i| {
        let u = urgency(&labels[i]);
        (u, if u < 2 { from_middle(&boxes[i]) } else { 0 })
    });
    for i in first.into_iter().chain(rest) {
        let (b, segs) = (&boxes[i], &labels[i]);
        let (whole, name) = (&segs[..], &segs[..segs.len().min(1)]);
        let usual = [
            (whole, (boxes, 0)),
            (name, (boxes, 0)),
            (whole, (&[][..], 0)),
            (name, (&[][..], 0)),
        ];
        let urgent = [
            (whole, (boxes, 0)),
            (whole, (boxes, (b.x1 - b.x0).max(0) / cell.0)),
            (whole, (&[][..], 0)),
            (name, (boxes, 0)),
            (name, (&[][..], 0)),
        ];
        let tries = if urgency(segs) < 2 {
            &urgent[..]
        } else {
            &usual[..]
        };
        let shown = tries
            .iter()
            .find_map(|&(s, how)| free_spot(grid, b, s, cell, how).map(|at| (at, s)));
        let forced = || {
            let len = segs.iter().map(|(t, _)| width(t)).sum::<usize>();
            let (col, base) = anchor(b, u16::try_from(len).unwrap_or(u16::MAX), cell);
            ((col, to_u16(base)), &segs[..])
        };
        if let Some(((col, row), s)) = shown.or_else(|| (first == Some(i)).then(forced)) {
            grid.put(col, row, s);
            out[i] = Some((col, row));
        }
    }
    out
}

/// Draws the selection brackets around a ship's box in the `Alert` tone.
pub fn corners(grid: &mut TextGrid, b: &LabelBox, cell: (i32, i32)) {
    let (cw, ch) = (cell.0.max(1), cell.1.max(1));
    let c0 = to_u16((b.x0 / cw).saturating_sub(1));
    let c1 = to_u16((b.x1 / cw).saturating_add(1).min(i32::from(COLS) - 1) - 1);
    let r0 = to_u16((b.top / ch).max(FIRST_ROW));
    let r1 = to_u16(b.waterline / ch);
    let mut mark = |col: u16, row: u16, s: &str| {
        grid.put(col, row, &[(s.to_string(), Tone::Alert)]);
    };
    mark(c0, r0, "┌─");
    mark(c1, r0, "─┐");
    mark(c0, r1, "└─");
    mark(c1, r1, "─┘");
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod extreme_tests;

#[cfg(test)]
mod avoid_tests;
