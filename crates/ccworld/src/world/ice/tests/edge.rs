//! The ice's edge asked of one world point at a time, for tests to hold the layer against.
//!
//! Must not know: pictures, land.

use super::super::super::fixed::Fx;
use super::super::super::geo::View;
use super::super::{Field, Shape, spot};

/// Whether the world point lies within the ice at `share` with the pool shrunk by `grow`.
pub(super) fn within(view: &View, share: u16, grow: Fx, wx: Fx, wy: Fx) -> bool {
    let pool = Shape::new(view);
    Field::new(pool, share, grow).is_some_and(|f| f.holds(&spot(wx, wy)))
}

/// Whether the world point is under the pack ice at `share`.
pub(super) fn is_iced(view: &View, share: u16, wx: Fx, wy: Fx) -> bool {
    within(view, share, 0, wx, wy)
}
