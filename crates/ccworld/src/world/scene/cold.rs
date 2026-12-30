//! A scene made again from nothing, for tests that judge what a scene keeps from its earlier
//! frames to save work: the copy holds none of it, so what it paints owes nothing to them.
//!
//! Must not know: who compares the pictures.

use super::Scene;

impl Scene {
    /// A new scene of the same view that carries over only what the next picture depends on:
    /// the snow level, the catch on the rack, the tents, the spotlight's glide, the flags
    /// running up, the share of ice shown and its thaw (docs/decisions/0152). Every layer,
    /// sprite and flake is made again.
    pub(crate) fn cold(&self) -> Scene {
        let mut cold = Scene::for_view(self.view);
        (cold.snow, cold.glide, cold.thaw) = (self.snow, self.glide, self.thaw);
        cold.sprites = self.sprites.hoists_alone();
        cold.set_catch(self.rack.catch());
        cold.rack.set_pictures(self.rack.piece().is_some());
        cold.set_tents(self.tents());
        // The share shown decides whether a fall thaws. The last part is one no paint gives, so
        // that the next paint builds the ice layer again.
        cold.ice_key = (self.ice_key.0, self.ice_key.1, u64::MAX);
        cold
    }
}
