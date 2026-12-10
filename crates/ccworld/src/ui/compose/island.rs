//! Where the keeper's label goes: across the middle of the lighthouse island, so it reads as the
//! island's name and not as one more ship's. Its cells follow from the window's size and the
//! label's width alone, so ships coming and going never move it.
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

/// Writes `label` at its [`spot`] in `grid` and returns that cell with the label's width.
pub(super) fn put(
    grid: &mut TextGrid,
    pic: &View,
    label: &[Seg],
    cell: (i32, i32),
) -> (u16, u16, u16) {
    let len = label.iter().map(|(text, _)| width(text)).sum::<usize>();
    let len = u16::try_from(len).unwrap_or(u16::MAX);
    let (col, row) = spot(pic, len, cell, grid.cols());
    grid.put(col, row, label);
    (col, row, len)
}

#[cfg(test)]
mod tests;
