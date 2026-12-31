//! The look of a working ship whose session shows no sign of life: slack sails and no wake.
//!
//! Must not know: pixels, what the label says, how long quiet takes.

use super::Placed;
use crate::model::types::FleetView;
use crate::world::ship::Sails;

/// Slackens the sails of every ship in `placed` whose session is quiet at `now_ms`, and takes
/// its wake away; [`crate::model::types::Session::quiet_ms`] alone says which those are. Where
/// a ship lies or sails is left as it is.
pub fn slacken(placed: &mut [Placed], view: &FleetView, now_ms: u64) {
    for p in placed {
        let s = view.ships.get(p.ship_idx);
        if s.is_some_and(|s| s.quiet_ms(now_ms).is_some()) {
            p.draw.look.sails = Sails::Slack;
            p.draw.wake = false;
        }
    }
}
