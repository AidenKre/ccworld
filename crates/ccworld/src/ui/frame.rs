//! The selection frame: a bright line round the selected ship (or the lighthouse), a dark edge
//! under it so it reads on pale ice as well as on dark water, pulsing slowly between a few
//! held colours. It is painted on the picture, after everything but the text, and the label
//! cells it lies on are reserved so that no text is ever laid over it.
//!
//! Must not know: sessions, files, terminal bytes, what the frame round is made of.

#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

use crate::ui::labels::{COLS, TextGrid};
use crate::world::canvas::Canvas;
use crate::world::extent::Rect;

/// The dark under the line.
const EDGE: Rgb = Rgb::new(4, 6, 12);
/// How much of the picture the dark edge hides, of 256.
const EDGE_ALPHA: u16 = 176;
/// The line's colours, dim to bright: the pulse goes up through them and back down. Even the
/// dimmest is a bright amber, well clear of the sea and the ice.
pub const LEVELS: [Rgb; 4] = [
    Rgb::new(255, 186, 72),
    Rgb::new(255, 206, 100),
    Rgb::new(255, 226, 132),
    Rgb::new(255, 244, 178),
];
/// The levels in the order of one cycle: up and down, the ends held once.
const CYCLE: [usize; 6] = [0, 1, 2, 3, 2, 1];
/// How long each step of the cycle is held. A step recolours every cell of the frame, so the
/// pulse changes one step in four ticks of 200 ms: slow, calm, and cheap to write.
pub const STEP_MS: u64 = 800;
/// Pixels across the inner terminal cell of a vertical side, and down that of a horizontal
/// side: the cell the line runs in, whatever the zoom.
const BAND: (i32, i32) = (2, 4);

/// The colour of the line `t_ms` into the animation.
#[must_use]
pub fn line_colour(t_ms: u64) -> Rgb {
    let step = usize::try_from(t_ms / STEP_MS % CYCLE.len() as u64).unwrap_or(0);
    LEVELS[CYCLE[step]]
}

/// The cells the frame lies on, as the outermost label cells of a rectangle, inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ring {
    /// Left column.
    pub col0: u16,
    /// Top row.
    pub row0: u16,
    /// Right column.
    pub col1: u16,
    /// Bottom row.
    pub row1: u16,
}

/// A cell index from a pixel coordinate, at least 0.
fn cell_of(px: i32, size: i32) -> i32 {
    px.div_euclid(size.max(1))
}

fn cell_u16(v: i32, lo: i32, hi: i32) -> u16 {
    u16::try_from(v.clamp(lo, hi.max(lo)).max(0)).unwrap_or(0)
}

impl Ring {
    /// The ring one cell outside `reach` (picture pixels, label cells of `cell` pixels), held
    /// inside the picture: columns `0..COLS`, rows `rows.0..=rows.1`. A side that would run
    /// past the limits is held on them, so the frame is drawn whole and never under the top
    /// bar, the keeper's answer or the panel.
    #[must_use]
    pub fn round(reach: Rect, cell: (i32, i32), rows: (i32, i32)) -> Ring {
        let last = i32::from(COLS) - 1;
        Ring {
            col0: cell_u16(cell_of(reach.x0, cell.0).saturating_sub(1), 0, last),
            row0: cell_u16(cell_of(reach.y0, cell.1).saturating_sub(1), rows.0, rows.1),
            col1: cell_u16(cell_of(reach.x1, cell.0).saturating_add(1), 0, last),
            row1: cell_u16(cell_of(reach.y1, cell.1).saturating_add(1), rows.0, rows.1),
        }
    }

    /// Every cell of the ring, once.
    #[must_use]
    pub fn cells(&self) -> Vec<(u16, u16)> {
        let mut out = Vec::new();
        for col in self.col0..=self.col1 {
            out.push((col, self.row0));
            if self.row1 > self.row0 {
                out.push((col, self.row1));
            }
        }
        for row in self.row0 + 1..self.row1 {
            out.push((self.col0, row));
            if self.col1 > self.col0 {
                out.push((self.col1, row));
            }
        }
        out
    }

    /// Keeps the cells of the ring free of text: nothing is written there afterwards.
    pub fn reserve(&self, grid: &mut TextGrid) {
        for (col, row) in self.cells() {
            grid.reserve(col, row);
        }
    }

    /// The picture pixels the line runs along, as the outer box of its dark edge: the ring's
    /// own box with its sides taken in to the inner terminal cell of each side.
    fn edge_box(&self, cell: (i32, i32)) -> Rect {
        let (cw, ch) = cell;
        let side = |v: u16| i32::from(v);
        Rect {
            x0: side(self.col0) * cw + cw - BAND.0,
            y0: side(self.row0) * ch + ch - BAND.1,
            x1: (side(self.col1) + 1) * cw - cw + BAND.0 - 1,
            y1: (side(self.row1) + 1) * ch - ch + BAND.1 - 1,
        }
    }

    /// Paints the frame on `canvas` in `line`: every ring cell darkened, then a line `k`
    /// pixels thick (as the picture is magnified) along the inner terminal cell of each side,
    /// where it is nearest the ship. The line is the only part that changes with the pulse.
    pub fn paint(&self, canvas: &mut Canvas, cell: (i32, i32), k: i32, line: Rgb) {
        for (col, row) in self.cells() {
            let (x, y) = (i32::from(col) * cell.0, i32::from(row) * cell.1);
            canvas.rect((x, y), (x + cell.0 - 1, y + cell.1 - 1), EDGE, EDGE_ALPHA);
        }
        let b = self.edge_box(cell);
        let t = k.max(1);
        let mut bar = |p0: (i32, i32), p1: (i32, i32)| canvas.rect(p0, p1, line, 256);
        bar((b.x0, b.y0 + 1), (b.x1, b.y0 + t));
        bar((b.x0, b.y1 - t), (b.x1, b.y1 - 1));
        bar((b.x0, b.y0 + 1), (b.x0 + t - 1, b.y1 - 1));
        bar((b.x1 - t + 1, b.y0 + 1), (b.x1, b.y1 - 1));
    }
}
