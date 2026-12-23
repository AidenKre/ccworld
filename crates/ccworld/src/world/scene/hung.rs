//! What tests of the fish racks ask of a scene: standing things painted with bars of a chosen
//! length, the picture a changed bar must equal, and whether a change waits to be shown.
//!
//! Must not know: who compares the pictures.

use super::{Scene, paint_fixed};
use crate::world::layer::Layer;
use crate::world::things::racks::Heights;

impl Scene {
    /// Replaces the standing things of a scene that has painted no frame by ones painted with
    /// fish of `heights` on the racks.
    pub(crate) fn paint_statics_hung(&mut self, heights: &Heights) {
        let sea = self.sea.to_canvas();
        let mut all = sea.clone();
        paint_fixed(&mut all, &self.view, &self.mask, true, heights);
        let covered = all.pixels().iter().zip(sea.pixels());
        let pixels = covered.map(|(&p, &s)| (p != s).then_some(p));
        self.statics = Layer::from_pixels(pixels, self.view.w);
    }

    /// Whether a bar changed that no picture shows yet.
    pub(crate) fn racks_changed(&self) -> bool {
        self.racks.is_changed()
    }
}
