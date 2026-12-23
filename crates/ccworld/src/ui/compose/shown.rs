//! What the caller has the world show from frame to frame: which snow falls, what hangs on
//! the fish rack and whether pictures are laid over the cells.
//!
//! Must not know: the fleet, or what either stands for.

use super::Composer;
use crate::world::scene::Scene;
use crate::world::snowfall::Snow;
use crate::world::things::racks::Catch;

impl Composer {
    /// Lets `snow` fall from the next frame on.
    pub fn set_snow(&mut self, snow: Snow) {
        if snow != self.snow {
            self.snow = snow;
            self.snowing.stop();
        }
    }

    /// Which snow falls.
    #[must_use]
    pub fn snow(&self) -> Snow {
        self.snow
    }

    /// Has the fish rack show `catch` from the next frame on.
    pub fn set_catch(&mut self, catch: Catch) {
        if catch != self.catch {
            self.catch = catch;
            self.snowing.stop();
        }
    }

    /// What the fish rack shows.
    #[cfg(test)]
    pub(crate) fn catch(&self) -> Catch {
        self.catch
    }
}

/// Gives `scene` what it is to show in its next frame.
pub(super) fn dress(scene: &mut Scene, (snow, catch): (Snow, &Catch), pictures: bool) {
    scene.set_snow(snow);
    scene.set_catch(catch);
    scene.set_pictures(pictures);
}
