//! The picture every frame starts from: the sea of the step with the ice and the statics over
//! it. A large scene, whose frame tracks its writes, holds it as runs and builds it in the
//! frame's pixels; a small one holds pixels, since its frame takes the whole picture again on
//! every paint and a copy costs less than reading runs.
//!
//! Must not know: the clock, ships, sessions, files, cells.

use super::super::canvas::{Backing, Canvas, Packed};
use super::super::layer::Layer;

/// The base picture of a scene, as it is held.
#[derive(Debug)]
pub(super) enum Base {
    /// As a canvas of its own.
    Pixels(Canvas),
    /// As runs.
    Runs(Backing),
}

impl Base {
    /// Makes the base anew: `sea` with the layers of `over` laid over it in turn. `frame`,
    /// which is to take the base with [`Base::put_into`] next, may be painted over. A frame
    /// that tracks is changed for its reader only where the new base differs from the old.
    pub(super) fn build(&mut self, sea: &Packed, over: [&Layer; 2], frame: &mut Canvas) {
        match self {
            Base::Pixels(base) => compose(base, sea, over),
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
fn compose(canvas: &mut Canvas, sea: &Packed, over: [&Layer; 2]) {
    sea.unpack_into(canvas);
    for layer in over {
        canvas.lay(layer, (0, 0));
    }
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
