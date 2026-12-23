//! The pictures over a composed frame: which dories of the scene are shown, those nothing
//! covers, and where in device pixels (docs/decisions/0180). A dory is covered when the box of
//! its picture touches a bar, a cell the text layer writes (the labels, and the cells the
//! selection marker keeps), or a box drawn over the frame.
//!
//! Must not know: terminal bytes, what the labels say.

use std::sync::Arc;

use ccworld_term::{Picture, Sprite};

use super::Composer;
use crate::render::octant::TextCell;
use crate::text;
use crate::world::dory::{Afloat, Look};

#[cfg(test)]
mod tests;

/// Picture pixels across and down a cell.
const CELL: (i32, i32) = (2, 4);

/// A rectangle of cells: left column, top row, columns and rows.
pub(crate) type Cells = (u16, u16, u16, u16);

/// The dories shown over the last frame, and their pictures at the last cell size asked for.
#[derive(Debug, Default)]
pub(super) struct Shown {
    dories: Vec<Afloat>,
    cell: (u16, u16),
    pictures: [Option<Arc<Picture>>; Look::COUNT],
}

/// The columns and rows the picture of `dory` touches, as inclusive (left, top, right, bottom).
fn touched(dory: &Afloat) -> (i32, i32, i32, i32) {
    let (x, y, w, h) = dory.look.bounds();
    let (x, y) = (dory.at.0 + x, dory.at.1 + y);
    (
        x.div_euclid(CELL.0),
        y.div_euclid(CELL.1),
        (x + w - 1).div_euclid(CELL.0),
        (y + h - 1).div_euclid(CELL.1),
    )
}

/// Whether the picture of `dory` touches a cell of `(left, top, right, bottom)`.
fn meets(dory: &Afloat, (left, top, right, bottom): (i32, i32, i32, i32)) -> bool {
    let (x0, y0, x1, y1) = touched(dory);
    x0 <= right && x1 >= left && y0 <= bottom && y1 >= top
}

impl Shown {
    /// Shows none.
    pub(super) fn clear(&mut self) {
        self.dories.clear();
    }

    /// Takes the dories the scene has on the water, all of them until [`Shown::keep`].
    pub(super) fn take(&mut self, afloat: &[Afloat]) {
        self.dories.clear();
        self.dories.extend_from_slice(afloat);
    }

    /// Keeps those that stay in the pixel rows `interior`, between the bars, and off every cell
    /// of `text`.
    pub(super) fn keep(&mut self, text: &[TextCell], interior: (i32, i32)) {
        let rows = (interior.0 / CELL.1, interior.1 / CELL.1);
        self.dories.retain(|d| {
            let (_, y0, _, y1) = touched(d);
            y0 >= rows.0 && y1 <= rows.1
        });
        if self.dories.is_empty() {
            return;
        }
        for t in text {
            let (col, row) = (i32::from(t.col), i32::from(t.row));
            let right = col + i32::from(text::is_wide(t.ch));
            self.dories.retain(|d| !meets(d, (col, row, right, row)));
        }
    }
}

impl Composer {
    /// Stops showing the dories that touch `cells`: a box has been drawn there over the last
    /// composed frame.
    pub(crate) fn cover(&mut self, (col, row, cols, rows): Cells) {
        let (left, top) = (i32::from(col), i32::from(row));
        let area = (
            left,
            top,
            left + i32::from(cols) - 1,
            top + i32::from(rows) - 1,
        );
        self.afloat.dories.retain(|d| !meets(d, area));
    }

    /// The pictures to show over the last composed frame, in a terminal whose cells are `cell`
    /// device pixels.
    pub fn sprites(&mut self, cell: (u16, u16)) -> Vec<Sprite> {
        let shown = &mut self.afloat;
        if shown.cell != cell {
            shown.cell = cell;
            shown.pictures = Default::default();
        }
        shown
            .dories
            .iter()
            .map(|d| {
                let picture = shown.pictures[d.look.index()]
                    .get_or_insert_with(|| Arc::new(d.look.picture(cell)));
                let (x, y, _, _) = d.look.bounds();
                let across = (d.at.0 + x) * i32::from(cell.0);
                let down = (d.at.1 + y) * i32::from(cell.1);
                Sprite {
                    key: d.key,
                    picture: Arc::clone(picture),
                    x: across.div_euclid(CELL.0),
                    y: down.div_euclid(CELL.1),
                }
            })
            .collect()
    }
}
