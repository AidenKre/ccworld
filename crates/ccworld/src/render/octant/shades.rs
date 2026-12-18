//! Full-width blends applied while sampling picture cells.
//!
//! Must not know which UI elements or scene layers are drawn in the rows.

use ccworld_term::Rgb;

use super::{Held, Key, settle};
use crate::world::canvas::{Alpha, blend_toward};

/// Two disjoint bands of whole rows, one starting at the top and one ending at the bottom.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowShades {
    /// The first row below the top band and the first row in the bottom band.
    edges: (u16, u16),
    /// The colour both bands blend toward.
    colour: Rgb,
    /// The opacities of the top and bottom bands.
    alpha: (Alpha, Alpha),
}

impl RowShades {
    /// Creates shades for rows before `edges.0` and from `edges.1` down, with their respective
    /// opacities in `alpha`. The edges must be in ascending order or equal.
    pub(crate) fn new(edges: (u16, u16), colour: Rgb, alpha: (Alpha, Alpha)) -> Self {
        Self {
            edges,
            colour,
            alpha,
        }
    }

    /// The shade over this cell row, if it lies in either band.
    pub(super) fn at(self, row: usize) -> Option<Tint> {
        let alpha = if row < usize::from(self.edges.0) {
            self.alpha.0
        } else if row >= usize::from(self.edges.1) {
            self.alpha.1
        } else {
            return None;
        };
        Some(Tint(self.colour, alpha))
    }
}

/// The blend to apply to each pixel of a sampled cell.
#[derive(Clone, Copy)]
pub(super) struct Tint(Rgb, Alpha);

impl Tint {
    /// Prepares the same rounded blend as drawing a span with these settings.
    pub(super) fn blend(self) -> impl Fn(Rgb) -> Rgb {
        blend_toward(self.0, self.1)
    }
}

/// Compares the shaded pixels so even raw changes that round to the same colour keep the pen.
/// Returns what [`settle`] does.
#[inline]
pub(super) fn settle_tinted(
    seen: &mut Key,
    drawing: &mut Held,
    pen: &mut Option<(Rgb, Rgb)>,
    rows: [&[Rgb; 2]; 4],
    tint: Option<Tint>,
) -> u8 {
    if let Some(tint) = tint {
        let blend = tint.blend();
        let tinted = rows.map(|pair| pair.map(&blend));
        settle(seen, drawing, pen, tinted.each_ref())
    } else {
        settle(seen, drawing, pen, rows)
    }
}
