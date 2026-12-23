//! What is left of a picture when cells of it are taken: the rectangles of cells it may still
//! show in, each of which becomes one placement of the same picture (docs/decisions/0183).
//!
//! Must not know: what a picture shows, what takes its cells, terminal bytes.

use crate::world::fleet_draw::Piece;

#[cfg(test)]
mod tests;

/// A rectangle of cells, ends included: left, top, right, bottom.
pub(super) type Area = (i32, i32, i32, i32);

/// The cells both `a` and `b` hold; `None` when they share none.
pub(super) fn common(a: Area, b: Area) -> Option<Area> {
    let both = (a.0.max(b.0), a.1.max(b.1), a.2.min(b.2), a.3.min(b.3));
    (both.0 <= both.2 && both.1 <= both.3).then_some(both)
}

/// Takes the cells of `hole` out of `free`, rectangles that share no cell. A rectangle the
/// hole reaches into is replaced by what is left of it: the rows above the hole and the rows
/// below it whole, and what is beside the hole in the hole's rows. So a line of text across
/// a picture leaves it in at most four parts, however many chars the line has.
pub(super) fn take(free: &mut Vec<Area>, hole: Area) {
    for i in (0..free.len()).rev() {
        let whole = free[i];
        let Some(gone) = common(whole, hole) else {
            continue;
        };
        // What comes in its place shares no cell with the hole, and goes to the end, behind
        // what is still to be looked at.
        free.swap_remove(i);
        if whole.1 < gone.1 {
            free.push((whole.0, whole.1, whole.2, gone.1 - 1));
        }
        if whole.3 > gone.3 {
            free.push((whole.0, gone.3 + 1, whole.2, whole.3));
        }
        if whole.0 < gone.0 {
            free.push((whole.0, gone.1, gone.0 - 1, gone.3));
        }
        if whole.2 > gone.2 {
            free.push((gone.2 + 1, gone.1, whole.2, gone.3));
        }
    }
}

/// One picture of a ship and the cells it may show in.
#[derive(Debug)]
pub(super) struct Part {
    /// The picture and where it lies.
    pub(super) piece: Piece,
    /// The cells it touches.
    pub(super) touched: Area,
    /// The rectangles of `touched` still free; `None` while that is all of it.
    pub(super) free: Option<Vec<Area>>,
}

impl Part {
    /// `piece` with all its cells free. A cell is `cell` picture pixels.
    pub(super) fn whole(piece: &Piece, cell: (i32, i32)) -> Part {
        let (x, y) = piece.at;
        let right = x + i32::from(piece.picture.width) - 1;
        let bottom = y + i32::from(piece.picture.height) - 1;
        Part {
            piece: piece.clone(),
            touched: (
                x.div_euclid(cell.0),
                y.div_euclid(cell.1),
                right.div_euclid(cell.0),
                bottom.div_euclid(cell.1),
            ),
            free: None,
        }
    }

    /// Leaves it only what of it lies in `window`.
    pub(super) fn keep_to(&mut self, window: Area) {
        let inside = common(self.touched, window);
        if inside != Some(self.touched) {
            self.free = Some(inside.into_iter().collect());
        }
    }

    /// Takes the cells of `hole` from it.
    pub(super) fn lose(&mut self, hole: Area) {
        if common(self.touched, hole).is_some() {
            take(self.free.get_or_insert_with(|| vec![self.touched]), hole);
        }
    }
}
