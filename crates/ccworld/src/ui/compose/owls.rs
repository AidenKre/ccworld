//! How many owls fly: one for each running subagent of the keeper's own session, the number its
//! label gives. The sessions the keeper starts are ships and send none.
//!
//! Must not know: how an owl flies or looks, where a session's subagents are counted.

use super::afloat::Shown;
use crate::model::types::FleetView;
use crate::world::geo::View;

#[cfg(test)]
mod tests;

/// The owls `fleet` asks for; the flock draws no more than it can.
fn wanted(fleet: &FleetView) -> usize {
    let agents = fleet.keeper.as_ref().map_or(0, |k| k.subagents);
    usize::try_from(agents).unwrap_or(usize::MAX)
}

impl Shown {
    /// Flies as many owls as `fleet` asks for to `t_ms` over `view` and takes their pictures,
    /// all of them until [`Shown::keep`].
    pub(super) fn fly(&mut self, view: &View, fleet: &FleetView, t_ms: u64) {
        self.flock.want(wanted(fleet));
        let owls = self.flock.fly(view, t_ms);
        self.aloft(owls);
    }
}

#[cfg(test)]
impl super::Composer {
    /// The tick the flock stands at; `None` before the first frame.
    pub(crate) fn owls_tick(&self) -> Option<u64> {
        self.afloat.flock.tick()
    }
}
