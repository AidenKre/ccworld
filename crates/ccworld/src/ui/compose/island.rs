//! Where the keeper's label goes: across the middle of the lighthouse island, so it reads as the
//! island's name and not as one more ship's. Its first cell follows from the window's size and
//! the room the caller places it by, so neither ships coming and going nor the words' own width
//! moves it.
//!
//! Must not know: ships, sessions, how the label is worded or coloured.

use crate::text::width;
use crate::ui::labels::TextGrid;
use crate::ui::text::Seg;
use crate::world::geo::{BODY, View};

/// A cell index from a pixel-derived number: at least 0, at most `u16::MAX`.
fn to_u16(v: i32) -> u16 {
    u16::try_from(v.max(0)).unwrap_or(u16::MAX)
}

/// The cell a label of `len` cells starts at in picture `pic`, whose cells are `cell` pixels,
/// in a grid `cols` wide: on the row through the middle of the island's body, below the tower's
/// foot and far below the lamp, and centred on that middle. A label wider than the grid starts
/// at its left edge; one that would run off a side is moved in only as far as that side.
pub(super) fn spot(pic: &View, len: u16, cell: (i32, i32), cols: u16) -> (u16, u16) {
    let (cx, cy) = pic.to_screen(BODY.cx, BODY.cy);
    let (cw, ch) = (cell.0.max(1), cell.1.max(1));
    let len = i32::from(len);
    // The middle of pixel `cx` is cx + 0.5; the nearest start puts the label's middle there.
    let col = (2 * cx + 1 - len * cw + cw).div_euclid(2 * cw);
    let col = col.min(i32::from(cols) - len).max(0);
    (to_u16(col), to_u16(cy.div_euclid(ch)))
}

/// The row at or below `row` on which `len` cells from column `col` touch none of `clear`.
pub(super) fn below(clear: &[(u16, u16)], col: u16, len: u16, row: u16) -> u16 {
    let end = col.saturating_add(len);
    let hit = |r: u16| {
        clear
            .iter()
            .any(|&(c, cr)| cr == r && (col..end).contains(&c))
    };
    (row..=u16::MAX).find(|&r| !hit(r)).unwrap_or(row)
}

/// Writes `label` in `grid` from the [`spot`] of `room` cells, or as few rows under it as keep
/// those cells off every cell of `clear`, and returns that first cell with the label's own
/// width. `clear` holds the cells of the lighthouse's selection brackets whether or not it is
/// selected, so the label never covers them and never moves when the selection does.
#[cfg(test)]
pub(super) fn put(
    grid: &mut TextGrid,
    pic: &View,
    label: &[Seg],
    room: usize,
    cell: (i32, i32),
    clear: &[(u16, u16)],
) -> (u16, u16, u16) {
    let room_cells = u16::try_from(room).unwrap_or(u16::MAX);
    let at = spot(pic, room_cells, cell, grid.cols());
    put_at(grid, at, label, room, clear)
}

/// Writes `label` as `put` does, from the [`spot`] `at` that the picture and the cells gave:
/// the picture decides nothing else about where the label goes.
pub(super) fn put_at(
    grid: &mut TextGrid,
    (col, row): (u16, u16),
    label: &[Seg],
    room: usize,
    clear: &[(u16, u16)],
) -> (u16, u16, u16) {
    let len = label.iter().map(|(text, _)| width(text)).sum::<usize>();
    let len = u16::try_from(len).unwrap_or(u16::MAX);
    let room = u16::try_from(room).unwrap_or(u16::MAX);
    let row = below(clear, col, room, row);
    grid.put(col, row, label);
    (col, row, len)
}

#[cfg(test)]
mod tests;
