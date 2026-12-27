//! What the caller has the world show from frame to frame: which snow falls, what hangs on
//! the fish rack, how many owls fly, whether pictures are laid over the cells, what Enter does and whether the
//! porthole's key is named.
//!
//! Must not know: the fleet, or what either stands for.

use super::Composer;
use super::text::PortholeHint;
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

    /// Wants `want` owls out round the lighthouse from the next frame on, at most six. They
    /// are pictures over the cells ([`Composer::sprites`]); a new composer has none.
    pub fn set_owls(&mut self, want: usize) {
        self.afloat.flock.want(want);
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

/// What the panel says Enter does to a session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Enter {
    /// Goes to its window.
    #[default]
    Switches,
    /// Says where it runs.
    SaysWhere,
}

impl Composer {
    /// Says, from the next frame on, whether Enter switches to a session or says where it runs.
    pub fn set_switching(&mut self, switches: bool) {
        self.enter = if switches {
            Enter::Switches
        } else {
            Enter::SaysWhere
        };
    }

    /// Names the porthole's key in the hint, or not, from the next frame on.
    pub fn offer_porthole(&mut self, offered: bool) {
        self.porthole_hint = if offered {
            PortholeHint::Named
        } else {
            PortholeHint::Unnamed
        };
    }
}
