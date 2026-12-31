//! The picture every frame starts from: the sea of the step with the ice and the statics over
//! it. A large scene, whose frame tracks its writes, holds it as runs and builds it in the
//! frame's pixels; a small one holds pixels, since its frame takes the whole picture again on
//! every paint and a copy costs less than reading runs.
//!
//! Must not know: the clock, ships, sessions, files, cells.

use super::super::canvas::{Backing, Canvas, Packed};
use super::super::fair::{Stands, paint_stands};
use super::super::layer::Layer;
use super::super::things::racks::Rack;

/// What lies over the sea: the layers in turn, the rack and what stands on the ice.
type Over<'a> = ([&'a Layer; 2], &'a Rack, &'a Stands);

/// The base picture of a scene, as it is held.
#[derive(Debug)]
pub(super) enum Base {
    /// As a canvas of its own.
    Pixels(Canvas),
    /// As runs.
    Runs(Backing),
}

impl Base {
    /// Makes the base anew: `sea` with the layers of `over` laid over it in turn, then the
    /// rack and the fair. `frame`, which is to take the base with [`Base::put_into`] next, may
    /// be painted over. A frame that tracks is changed for its reader only where the new base
    /// differs from the old. `holds_sea` says that `frame` already holds `sea` pixel for pixel,
    /// so that a base held as runs need not write it there again.
    pub(super) fn build(&mut self, sea: &Packed, over: Over, frame: &mut Canvas, holds_sea: bool) {
        match self {
            Base::Pixels(base) => compose(base, sea, over),
            Base::Runs(runs) if holds_sea => frame.rebase(runs, |frame| lay_over(frame, over)),
            Base::Runs(runs) => frame.rebase(runs, |frame| compose(frame, sea, over)),
        }
    }

    /// Makes `frame`, of the base's size, equal to the base.
    pub(super) fn put_into(&self, frame: &mut Canvas) {
        match self {
            Base::Pixels(base) => frame.copy_from(base),
            Base::Runs(runs) => frame.restore_from(runs),
        };
    }
}

/// Paints `sea` on `canvas` and lays the layers of `over` on it.
fn compose(canvas: &mut Canvas, sea: &Packed, over: Over) {
    sea.unpack_into(canvas);
    lay_over(canvas, over);
}

/// Lays the layers of `over` on `canvas` in turn, then the rack, unless it is a picture, and
/// the fair.
fn lay_over(canvas: &mut Canvas, (layers, rack, fair): Over) {
    for layer in layers {
        canvas.lay(layer, (0, 0));
    }
    rack.lay(canvas);
    paint_stands(canvas, fair);
}

#[cfg(test)]
impl PartialEq<Canvas> for Base {
    /// Whether the picture held is `other`, pixel for pixel.
    fn eq(&self, other: &Canvas) -> bool {
        match self {
            Base::Pixels(canvas) => canvas == other,
            Base::Runs(runs) => {
                let mut canvas = Canvas::new(other.width(), other.height());
                canvas.restore_from(runs) && canvas == *other
            }
        }
    }
}
