//! The label grid: one label per ship, hung at a fixed spot under its hull.
//!
//! Must not know: files, terminal bytes, the layout of the harbour, which ship is where but its
//! own anchor.

mod patch;
mod widen;
mod wrap;

use super::text::{Seg, Tone, fit};
use crate::text::width;
pub use widen::widen;
use wrap::wrap;

/// Columns of the smallest window the harbour is drawn in.
pub const MIN_COLS: u16 = 136;
/// Rows of the smallest window: row 0 is the top bar, the last three rows the panel.
pub const MIN_ROWS: u16 = 40;
/// First row a ship label may use.
const FIRST_ROW: i32 = 1;
/// The most lines a label has.
const LINES: usize = 2;
/// Cells a label may take where its ship has no berth to share a dock with: twice the hull of the
/// largest rig (34 units, about 9 cells), so a name and its figure sit on one line when they can
/// and a ship under way keeps a label of the same shape the whole voyage.
pub const FREE_CELLS: u16 = 18;
/// Rows of the panel at the bottom of the grid.
pub const PANEL_ROWS: i32 = 3;
/// Rows under the last row a ship label's last line may use: the panel's and one more.
const BOTTOM_ROWS: i32 = PANEL_ROWS + 1;
/// The marker stored in the cell a wide char covers.
pub const COVERED: char = '\0';
/// The marker of a cell kept free of text. It is a control char, so it is never drawn, and
/// nothing is written over it.
pub const RESERVED: char = '\u{1}';

/// A grid of text cells laid over the picture. A wide char fills its own cell and puts
/// [`COVERED`] in the next one.
///
/// Which cells hold text is also kept as one bit each, set when a cell is written and never
/// cleared one by one, so listing the cells and emptying the grid visit the occupied words
/// only: a window's grid has 136,000 cells and a frame's text takes about 2,000 of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextGrid {
    /// Columns.
    cols: u16,
    /// Rows.
    rows: u16,
    /// Row-major cells; `None` is empty.
    cells: Vec<Option<(char, Tone)>>,
    /// Bit `i` is set exactly when `cells[i]` is `Some`.
    taken: Vec<u64>,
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
        let n = usize::from(cols) * usize::from(rows);
        TextGrid {
            cols,
            rows,
            cells: vec![None; n],
            taken: vec![0; n.div_ceil(64)],
        }
    }

    /// Empties the grid and gives it `cols` x `rows` cells. Of the same size, it blanks only the
    /// cells that hold text and keeps the memory; of another, it frees the old cells before it
    /// takes the new, so a window that shrinks holds no more than the new grid.
    pub fn reset(&mut self, cols: u16, rows: u16) {
        if (cols, rows) != (self.cols, self.rows) {
            *self = TextGrid::default();
            *self = TextGrid::new(cols, rows);
            return;
        }
        for (w, word) in self.taken.iter_mut().enumerate() {
            for bit in bits(std::mem::take(word)) {
                self.cells[w * 64 + bit] = None;
            }
        }
    }

    /// Writes `value` to cell `i`, which is inside the grid, and notes that it holds text.
    fn store(&mut self, i: usize, value: (char, Tone)) {
        self.cells[i] = Some(value);
        self.taken[i / 64] |= 1 << (i % 64);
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

    /// Keeps an empty cell free of text from now on: it counts as taken, is drawn as nothing,
    /// and is never written over. A cell that already holds text is left as it is. Used for the
    /// cells the selection marker lies on, after the labels, so the marker never cuts one.
    pub fn reserve(&mut self, col: u16, row: u16) {
        if let Some(i) = self.index(col, row).filter(|&i| self.cells[i].is_none()) {
            self.store(i, (RESERVED, Tone::Dim));
        }
    }

    /// Blanks the cell left of (`col`, `row`) if it holds text: the one empty cell a label keeps
    /// between its first cell and the text it lies over. An empty or reserved cell is left as
    /// it is.
    fn clear_before(&mut self, col: u16, row: u16) {
        let Some(left) = col.checked_sub(1) else {
            return;
        };
        if self.get(left, row).is_some() && !self.is_reserved(left, row) {
            self.set(left, row, (' ', Tone::Text));
        }
    }

    /// Replaces the last cell of the text that ends two cells left of `col` with `…`, so the one
    /// empty cell between that text and the one starting at `col` is not read as a space between
    /// two words of one label. A wide char it breaks is blanked; an empty or reserved cell is
    /// left as it is.
    fn cut_before_gap(&mut self, col: u16, row: u16) {
        let Some(last) = col.checked_sub(2) else {
            return;
        };
        if let Some((_, tone)) = self.get(last, row)
            && !self.is_reserved(last, row)
        {
            self.set(last, row, ('…', tone));
        }
    }

    /// Whether the cell is kept free of text.
    fn is_reserved(&self, col: u16, row: u16) -> bool {
        matches!(self.get(col, row), Some((RESERVED, _)))
    }

    /// Sets one cell, blanking the other half of any wide pair it breaks. A reserved cell stays
    /// as it is.
    fn set(&mut self, col: u16, row: u16, value: (char, Tone)) {
        let Some(i) = self.index(col, row) else {
            return;
        };
        if self.is_reserved(col, row) {
            return;
        }
        let partner = match self.cells[i] {
            Some((COVERED, _)) => col.checked_sub(1),
            Some((c, _)) if char_width(c) == 2 => Some(col + 1),
            _ => None,
        };
        if let Some(j) = partner.and_then(|p| self.index(p, row)) {
            self.store(j, (' ', Tone::Text));
        }
        self.store(i, value);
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
                // The covered half would land on a reserved cell and be lost.
                let blocked = w == 2 && self.is_reserved(at + 1, row);
                self.set(at, row, if blocked { (' ', *tone) } else { (ch, *tone) });
                if blocked {
                    at += 1;
                    continue;
                }
                if w == 2 {
                    self.set(at + 1, row, (COVERED, *tone));
                }
                at += w;
            }
        }
        at
    }

    /// Every occupied cell as (col, row, char, tone), row by row. The cell a wide char covers
    /// is listed with the char [`COVERED`]. It reads the occupancy bits, not the cells, so it
    /// takes time in proportion to the text and not to the window.
    pub fn iter(&self) -> impl Iterator<Item = (u16, u16, char, Tone)> + '_ {
        let cols = usize::from(self.cols.max(1));
        self.taken
            .iter()
            .enumerate()
            .flat_map(|(w, &word)| bits(word).map(move |bit| w * 64 + bit))
            .filter_map(move |i| {
                let (ch, tone) = self.cells[i]?;
                Some((to_u16_cell(i % cols), to_u16_cell(i / cols), ch, tone))
            })
    }

    /// [`TextGrid::iter`] collected.
    #[must_use]
    pub fn cells(&self) -> Vec<(u16, u16, char, Tone)> {
        self.iter().collect()
    }
}

/// The positions of the set bits of `word`, lowest first.
fn bits(word: u64) -> impl Iterator<Item = usize> {
    std::iter::successors((word != 0).then_some(word), |&w| {
        let rest = w & (w - 1);
        (rest != 0).then_some(rest)
    })
    .map(|w| w.trailing_zeros() as usize)
}

/// A cell index inside a grid whose sides are `u16` as that side.
fn to_u16_cell(v: usize) -> u16 {
    u16::try_from(v).unwrap_or(u16::MAX)
}

/// Where a ship's label hangs, in picture pixels. Only the ship's own place decides it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LabelAnchor {
    /// The left edge of the label's slot: the label's first cell is the one this pixel is in.
    pub left: i32,
    /// The last pixel row the ship takes up, with whatever is drawn round it that no label may
    /// lie on: the label starts on the cell row after the one this pixel row is in.
    pub below: i32,
    /// The width in pixels of the slot the ship's berth gives a label, from this ship's middle to
    /// the next berth's, or `None` for a ship that has none, which gets [`FREE_CELLS`].
    pub room: Option<i32>,
}

/// A pixel-derived number as a cell index: at least 0, at most `u16::MAX`.
fn to_u16(v: i32) -> u16 {
    u16::try_from(v.max(0)).unwrap_or(u16::MAX)
}

/// Cells wide the label of an anchor with `room` may be, when a cell is `cw` pixels wide: the
/// slot's cells less one empty cell, so two labels in neighbouring slots never touch. The
/// slot's width is itself taken a pixel short, as the two middles it is measured between are
/// each rounded to a pixel.
fn width_cells(room: Option<i32>, cw: i32) -> usize {
    room.map_or(usize::from(FREE_CELLS), |px| {
        usize::try_from(((px - 1).max(0) / cw - 1).max(1)).unwrap_or(1)
    })
}

/// The lines of a label and the cell its first line starts at.
struct Hung {
    /// First column.
    col: u16,
    /// Row of the first line.
    row: u16,
    /// One line or two.
    lines: Vec<Vec<Seg>>,
}

/// The cells an anchor gives a label: how wide its slot is and the cell it hangs from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LabelSpot {
    /// Cells wide the label may be.
    room: usize,
    /// Cells its name may run to, `room` or more; see [`widen()`].
    free: usize,
    /// First column.
    col: u16,
    /// Row of the first line.
    row: u16,
}

/// Where the label of `anchor` hangs in a grid of `cols` x `rows`, in cells. The grid's edges
/// move a label by the room the anchor gives it and by two lines, never by its words, so a
/// figure that grows or a second line that appears moves nothing.
#[must_use]
pub fn spot_of(anchor: &LabelAnchor, cell: (i32, i32), (cols, rows): (u16, u16)) -> LabelSpot {
    let cell = (cell.0.max(1), cell.1.max(1));
    let room = width_cells(anchor.room, cell.0);
    let reach = room.max(usize::from(FREE_CELLS));
    let max_col = (i32::from(cols) - i32::try_from(reach).unwrap_or(i32::MAX) - 1).max(0);
    let col = anchor.left.div_euclid(cell.0).clamp(0, max_col);
    let last = (i32::from(rows) - BOTTOM_ROWS - 1).max(FIRST_ROW);
    let row = anchor
        .below
        .div_euclid(cell.1)
        .saturating_add(1)
        .clamp(FIRST_ROW, last);
    LabelSpot {
        room,
        free: room,
        col: to_u16(col),
        row: to_u16(row),
    }
}

/// The lines `segs` make in the width `spot` gives and where they hang.
fn hang(spot: &LabelSpot, segs: &[Seg]) -> Hung {
    // The second line, which holds the state, may be wider than the name's slot: the label to
    // its right is drawn later and cuts only what lies past the slot.
    let reach = spot.room.max(usize::from(FREE_CELLS));
    let mut lines = wrap(segs, spot.room, reach);
    // The slot alone decides between one line and two, so a label keeps its shape as its
    // neighbours move; a name that may run past the slot is cut again, to the cells it has.
    if spot.free > spot.room
        && let Some(head) = lines.first_mut()
    {
        *head = fit(&segs[..1], spot.free);
    }
    Hung {
        col: spot.col,
        row: spot.row,
        lines,
    }
}

/// Whether a label says more than a name and a figure of how busy its ship is: its state, in a
/// tone that asks for a person or reports an end.
fn urgent(label: &[Seg]) -> bool {
    label
        .iter()
        .skip(1)
        .any(|(_, tone)| matches!(tone, Tone::Alert | Tone::Danger | Tone::Good))
}

/// Whether a label gives its ship's state in words, whichever tone: the [`urgent`] ones and the
/// quiet `limit`. Its name is not covered by a figure.
fn stated(label: &[Seg]) -> bool {
    urgent(label) || label.iter().skip(1).any(|(_, tone)| *tone == Tone::Quiet)
}

/// `line`, which starts at (`col`, `row`), cut with `…` before the first of the `names` spans
/// it would reach, and empty when it starts inside one.
fn clip(line: &[Seg], col: u16, row: u16, names: &[(u16, u16, u16)]) -> Vec<Seg> {
    let room = names
        .iter()
        .filter(|&&(r, _, to)| r == row && to > col)
        .map(|&(_, from, _)| usize::from(from.saturating_sub(col)))
        .min();
    room.map_or_else(|| line.to_vec(), |cells| fit(line, cells))
}

/// Writes one label per anchor, each at the one spot its own anchor gives, and returns where
/// each label's first line starts, in input order. A label that does not fit on a line in the
/// width of its slot goes on a second line below the first, and a line that still does not fit
/// is cut with `…`; see [`FREE_CELLS`] and [`LabelAnchor::room`]. A name also runs past its slot
/// into free cells, as [`widen()`] says. Labels may lie over each other:
/// they are drawn from left to right, each over the one before, and the `top` label is drawn
/// last. Every first line is drawn before any second line, so a state is never covered by
/// another ship's name, and the second line of a label that gives only a figure stops short of
/// the name of a ship that states something, so a figure never cuts a name. A label that tells
/// of a ship needing a person blanks the cell before its first one when another label's text is
/// there, so its name never runs on from it. A state that starts one cell after another label's
/// name cuts that name's last cell to `…`, so the two do not read as one. A cell the grid holds as [`RESERVED`] is never
/// written.
///
/// An anchor past the last label gets no label.
pub fn place_labels(
    grid: &mut TextGrid,
    anchors: &[LabelAnchor],
    labels: &[Vec<Seg>],
    cell: (i32, i32),
    top: Option<usize>,
) -> Vec<(u16, u16)> {
    let size = (grid.cols(), grid.rows());
    let mut spots: Vec<LabelSpot> = anchors.iter().map(|a| spot_of(a, cell, size)).collect();
    let reserved: Vec<(u16, u16)> = grid
        .iter()
        .filter(|&(_, _, ch, _)| ch == RESERVED)
        .map(|(col, row, ..)| (col, row))
        .collect();
    widen(&mut spots, labels, size.0, &reserved, None);
    place_spots(grid, &spots, labels, top)
}

/// [`place_labels`] for anchors already turned into the cells they give, [`widen()`]ed or not.
pub fn place_spots(
    grid: &mut TextGrid,
    spots: &[LabelSpot],
    labels: &[Vec<Seg>],
    top: Option<usize>,
) -> Vec<(u16, u16)> {
    let n = spots.len().min(labels.len());
    let hung: Vec<Hung> = (0..n).map(|i| hang(&spots[i], &labels[i])).collect();
    let top = top.filter(|&t| t < n);
    // Left to right, so a label's right neighbour covers its far end and never its start, and
    // the `top` label last. All the first lines go down before any second line, so a state,
    // which is on the second line of a label that is cut, is never covered by another ship's
    // name.
    let mut order: Vec<usize> = (0..n).filter(|&i| Some(i) != top).collect();
    order.sort_by_key(|&i| hung[i].col);
    order.extend(top);
    let mut written: Vec<(u16, u16, u16)> = Vec::new();
    // The first lines of the labels that state something, where a figure's second line stops
    // short instead of covering a name that tells of a ship needing a person.
    let mut names: Vec<(u16, u16, u16)> = Vec::new();
    for depth in 0..LINES {
        for &i in &order {
            let h = &hung[i];
            let Some(line) = h.lines.get(depth) else {
                continue;
            };
            let row = h.row.saturating_add(u16::try_from(depth).unwrap_or(0));
            let loud = stated(&labels[i]);
            let line = if depth > 0 && !loud {
                clip(line, h.col, row, &names)
            } else {
                line.clone()
            };
            // A label that tells of a waiting ship keeps its name a word of its own against
            // the label it lies over, and not against the scene's text.
            let after = |&(r, from, to): &(u16, u16, u16)| r == row && from < h.col && h.col <= to;
            if urgent(&labels[i]) && written.iter().any(after) {
                grid.clear_before(h.col, row);
            }
            // A state starting one empty cell after another label's name reads as that name's
            // own state, so the name is cut short to leave a wider gap.
            let abuts =
                |&(r, from, to): &(u16, u16, u16)| r == row && from < h.col && h.col == to + 1;
            if depth > 0 && loud && written.iter().any(abuts) {
                grid.cut_before_gap(h.col, row);
            }
            let end = grid.put(h.col, row, &line);
            written.push((row, h.col, end));
            if depth == 0 && loud {
                names.push((row, h.col, end));
            }
        }
    }
    hung.iter().map(|h| (h.col, h.row)).collect()
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod extreme_tests;

#[cfg(test)]
mod figure_tests;

#[cfg(test)]
mod grid_tests;

#[cfg(test)]
mod avoid_tests;

#[cfg(test)]
mod crowd_tests;

#[cfg(test)]
mod size_tests;

#[cfg(test)]
mod occupancy_tests;

#[cfg(test)]
mod patch_tests;

#[cfg(test)]
mod wrap_tests;

#[cfg(test)]
mod widen_tests;
