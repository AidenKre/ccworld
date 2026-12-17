//! The order a row's changed cells are written in: of the next few cells still to write, the
//! one that needs the fewest colour changes first, so that a colour the terminal holds is used
//! again before it is replaced. Every cell is written once, to the same place with the same
//! style, so the screen is the one the cells in column order give.
//!
//! Must not know: which cells changed or why, sessions.

use super::Pen;
use super::plan::Plan;
use crate::frame::{Cell, Frame, Style};

/// How many of the cells still to write are looked at to pick the next one. Measured on the
/// snow benchmark: 4 gives 4% fewer bytes, 8 gives 6%, 10 gives 7% for 1 to 2% more
/// instructions a frame, 16 gives 8% for 2.4% more.
const WINDOW: usize = 10;

/// The fewest cells a frame has for its rows to be reordered. A smaller frame is at most a few
/// kilobytes whatever it holds, and its bytes are not worth the look.
const MIN_AREA: usize = 1024;

/// What one colour change weighs against the cost of the cursor move, which is 9 bytes or
/// fewer, so that the moves only choose between cells that need as many colours changed.
const COLOUR: u32 = 16;

/// What a cursor move costs when it is not along the row.
const FAR: u32 = 9;

/// One cell to write.
#[derive(Clone, Copy)]
struct Todo {
    col: u32,
    ch: char,
    style: Style,
}

/// The changed cells of one row, in column order until [`Row::write`] takes them.
pub(super) struct Row {
    cells: Vec<Todo>,
    /// How many cells are looked at to pick the next: 1 writes in column order.
    window: usize,
    /// Whether the frame is big enough for the order to matter.
    big: bool,
}

/// Whether the terminal draws `ch` one cell wide, as the frame counts it: ASCII, the block
/// elements and the octants. Where a char is drawn wider, the cells after it on the row shift
/// until the next absolute move, and which cells those are would depend on the order.
fn plain(ch: char) -> bool {
    matches!(ch, ' '..='~' | '\u{2580}'..='\u{259F}' | '\u{1CD00}'..='\u{1CDFF}')
}

impl Row {
    /// A row of a frame of `area` cells.
    pub(super) fn new(area: usize) -> Row {
        Row {
            cells: Vec::new(),
            window: 1,
            big: area >= MIN_AREA,
        }
    }

    /// Collects the cells of the row at `first`, `len` long, that `plan` writes, looking only at
    /// the offsets `candidates` gives, in column order. False, with the cells to be written in
    /// column order by the caller, when one is not a glyph, or sits before a covered cell, so
    /// that the cursor is unknown after it.
    pub(super) fn gather(
        &mut self,
        plan: &Plan,
        next: &Frame,
        (first, len): (usize, usize),
        candidates: impl Iterator<Item = usize>,
    ) -> bool {
        self.cells.clear();
        self.window = if self.big { WINDOW } else { 1 };
        for x in candidates {
            let i = first + x;
            if !plan.wants(i, next) {
                continue;
            }
            let Some(Cell::Glyph { ch, style }) = next.cell_at(i) else {
                return false;
            };
            if x + 1 < len && next.cell_at(i + 1) == Some(Cell::Covered) {
                return false;
            }
            self.push(x, ch, style);
        }
        true
    }

    /// Collects the cells of `line`, which are of one row and in column order, that differ
    /// between `prev` and `next`; all of them are glyphs with no covered cell after.
    pub(super) fn gather_listed(&mut self, prev: &Frame, next: &Frame, line: &[(u16, u16)]) {
        self.cells.clear();
        self.window = if self.big { WINDOW } else { 1 };
        for &(col, row) in line {
            let old = prev.get(col, row);
            if let Some(new @ Cell::Glyph { ch, style }) = next.get(col, row)
                && old != Some(new)
            {
                self.push(usize::from(col), ch, style);
            }
        }
    }

    fn push(&mut self, col: usize, ch: char, style: Style) {
        if !plain(ch) {
            self.window = 1;
        }
        self.cells.push(Todo {
            col: u32::try_from(col).unwrap_or(u32::MAX),
            ch,
            style,
        });
    }

    /// Writes the gathered cells in the order described above; returns how many were written.
    pub(super) fn write(&mut self, pen: &mut Pen, row: u32) -> usize {
        let mut written = 0;
        for head in 0..self.cells.len() {
            let from = pen.at.filter(|&(_, r)| r == row).map(|(c, _)| c);
            let end = (head + self.window).min(self.cells.len());
            let mut best = (u32::MAX, 0);
            for (k, c) in self
                .cells
                .get(head..end)
                .unwrap_or_default()
                .iter()
                .enumerate()
            {
                let cost = colours(pen.style, c.style) * COLOUR + distance(from, c.col);
                if cost < best.0 {
                    best = (cost, k);
                }
            }
            if let Some(window) = self.cells.get_mut(head..=head + best.1) {
                window.rotate_right(1);
            }
            if let Some(&c) = self.cells.get(head)
                && pen.cell(
                    c.col,
                    row,
                    Cell::Glyph {
                        ch: c.ch,
                        style: c.style,
                    },
                )
            {
                written += 1;
            }
        }
        written
    }
}

/// How many of the colours of `to` the terminal does not hold, when it holds `held`.
fn colours(held: Option<Style>, to: Style) -> u32 {
    match held {
        None => 2,
        Some(s) => u32::from(s.fg != to.fg) + u32::from(s.bg != to.bg),
    }
}

/// What it takes, in bytes about, to put the cursor at `col` when it is at `from` of the same
/// row, if it is: only forward moves are relative.
fn distance(from: Option<u32>, col: u32) -> u32 {
    match from {
        Some(f) if f <= col => match col - f {
            0 => 0,
            1 => 3,
            2..=9 => 4,
            _ => 5,
        },
        _ => FAR,
    }
}
