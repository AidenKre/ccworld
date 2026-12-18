//! The cells a label can touch and the blanking of a rectangle of them, which let a grid write
//! one label again while the labels beside it stay as they are.
//!
//! Must not know: which ship a label is for, what its words say.

use super::{FREE_CELLS, LINES, LabelSpot, Seg, TextGrid};
use crate::text::width;
use crate::ui::text::cells;
use std::ops::Range;

/// Cells left of a label's own that writing it changes: the one empty cell a label keeps before
/// a name it lies over, and the last cell of a name that a state two cells on cuts. Nothing it
/// writes lies right of its last cell, so there is no such margin on that side.
const SPILL_LEFT: u16 = 2;

impl LabelSpot {
    /// The columns and the rows of every cell the label `words` hung from this spot reads or
    /// writes. A label that fits the slot is one line of its own width; else the name is cut to
    /// the slot on the first line and the figure, cut to [`FREE_CELLS`] or the slot, whichever
    /// is wider, goes on the second. Two labels whose cells do not meet write the same cells
    /// whether they are written together or one at a time.
    #[must_use]
    pub fn touched(&self, words: &[Seg]) -> (Range<u16>, Range<u16>) {
        let total = cells(words);
        let reach = self.room.max(usize::from(FREE_CELLS));
        let (wide, lines) = if total <= self.room {
            (total, 1)
        } else {
            let name = words.first().map_or(0, |(text, _)| width(text));
            // The second line starts at the figure's first word, with no spaces before it.
            let spaces = words.get(1).map_or(0, |(text, _)| {
                width(text).saturating_sub(width(text.trim_start()))
            });
            let figure = total.saturating_sub(name).saturating_sub(spaces).min(reach);
            (name.min(self.room).max(figure), LINES)
        };
        let wide = u16::try_from(wide).unwrap_or(u16::MAX);
        let from = self.col.saturating_sub(SPILL_LEFT);
        let to = self.col.saturating_add(wide);
        let down = u16::try_from(lines).unwrap_or(u16::MAX);
        (from..to, self.row..self.row.saturating_add(down))
    }
}

impl TextGrid {
    /// Empties the cells of `cols` x `rows` that lie inside the grid, as [`TextGrid::reset`] does
    /// all of them, so the occupancy bits keep matching the cells.
    pub fn blank(&mut self, cols: &Range<u16>, rows: &Range<u16>) {
        for row in rows.start..rows.end.min(self.rows) {
            for col in cols.start..cols.end.min(self.cols) {
                if let Some(i) = self.index(col, row) {
                    self.cells[i] = None;
                    self.taken[i / 64] &= !(1 << (i % 64));
                }
            }
        }
    }
}
