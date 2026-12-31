//! Which ships the men on shore walk out to meet: those that hold a berth of the wooden docks
//! and wait for the person. A blocked ship that waits offshore for a berth has no wharf to
//! stand on and gets none.
//!
//! Must not know: how a man walks or looks.

use super::ComposeInput;
use super::afloat::Shown;
use crate::model::types::Activity;
use crate::ui::ships::{Harbour, Placed};
use crate::world::layout::Area;
use crate::world::scene::Scene;
use crate::world::wharfman::{Call, PLACES};

#[cfg(test)]
mod tests;

/// The ships of `placed` that wait at the wooden docks at `input`'s moment, by berth.
fn calls((placed, harbour): (&[Placed], &Harbour), input: &ComposeInput) -> [Option<Call>; PLACES] {
    let mut calls = [None; PLACES];
    for ship in placed {
        let session = &input.view.ships[ship.ship_idx];
        let Activity::Blocked { since_ms, .. } = session.activity else {
            continue;
        };
        if let Some((Area::Pier, berth)) = harbour.layout.held(&session.id)
            && let Some(call) = calls.get_mut(berth)
        {
            let key = ship.draw.key;
            *call = Some(Call {
                ship: key,
                waited_ms: input.now_ms.saturating_sub(since_ms),
                moored: harbour.motion.voyage(key, input.t_ms).is_none(),
            });
        }
    }
    calls
}

impl Shown {
    /// Walks the men to `input`'s moment, takes their pictures, all of them until
    /// [`Shown::keep`], and gives `scene` their footprints. Where no picture is laid over the
    /// cells there is no man to see, so there are no footprints either.
    pub(super) fn meet(
        &mut self,
        scene: &mut Scene,
        ships: (&[Placed], &Harbour),
        input: &ComposeInput,
    ) {
        if !self.on {
            self.men.settle();
            scene.set_prints(&[]);
            return;
        }
        let view = *scene.view();
        scene.set_prints(self.ashore(&view, &calls(ships, input), input.t_ms));
    }
}
