//! When the frost fair stands and what it keeps off: it lasts while a plan limit is in force,
//! and stands clear of every ship's place, of the longest its label can be, of the water
//! its dories fish in and of the fish rack.
//!
//! Must not know: how a tent or a skater looks, where the plot is looked for.

use super::ComposeInput;
use super::afloat::Shown;
use crate::model::types::{Activity, Session};
use crate::text::width;
use crate::ui::labels::FREE_CELLS;
use crate::ui::ships::Placed;
use crate::world::extent::Rect;
use crate::world::fair::{Fair, Season};
use crate::world::geo::View;
use crate::world::ice::ICE_FULL;
use crate::world::scene::Scene;

#[cfg(test)]
mod tests;

/// How far a ship with its collar of ice and its brackets reaches from the middle of its
/// waterline, in pixels: to either side, and up.
const SHIP: (i32, i32) = (20, 26);
/// How much farther up the smoke of a burning ship reaches.
const SMOKE: i32 = 12;
/// How far below a waterline the second row of its label ends.
const LABEL_DOWN: i32 = 18;
/// The farthest right of a ship's middle a label starts: a pier's, one cell in from the stern
/// of the smallest rig.
const LABEL_FROM: i32 = -4;
/// How far a ship's dories fish from its middle: to either side, and up and down.
const DORIES: (i32, i32) = (58, 26);

/// The fair at `input`'s moment, if one stands.
fn season(input: &ComposeInput) -> Option<Season> {
    let limit = input.view.plan_limit.as_ref()?;
    let ends_ms = limit.resets_at_s.saturating_mul(1000);
    Season::at(limit.hit_ms, ends_ms, input.now_ms)
}

/// The pixels of `view` that `session` may take, whatever it says, lying at `ship`'s berth.
fn taken(view: &View, ship: &Placed, session: &Session) -> Rect {
    let (x, y) = view.to_screen(ship.berth.0, ship.berth.1);
    let cell = view.label_cell().0;
    let name = i32::try_from(width(&session.name)).unwrap_or(i32::MAX / 4);
    let label = cell.saturating_mul(name.max(i32::from(FREE_CELLS)) + 1);
    // A label that would run out of the window is drawn as far left as it needs.
    let pushed = view.w - cell * (i32::from(FREE_CELLS) + 2);
    let smoke = match session.activity {
        Activity::Error { .. } => SMOKE,
        _ => 0,
    };
    let hull = Rect {
        x0: (x - SHIP.0).min(pushed),
        y0: y - SHIP.1 - smoke,
        x1: (x + SHIP.0).max(x.saturating_add(LABEL_FROM).saturating_add(label)),
        y1: y + LABEL_DOWN,
    };
    if session.subagents == 0 {
        return hull;
    }
    hull.union(Rect {
        x0: x - DORIES.0,
        y0: y - DORIES.1,
        x1: x + DORIES.0,
        y1: y + DORIES.1,
    })
}

impl Shown {
    /// Gives `scene` the tents that stand at `input`'s moment, off all the ships of
    /// `placed` and the fish rack.
    pub(super) fn pitch(&mut self, scene: &mut Scene, placed: &[Placed], input: &ComposeInput) {
        let Some(season) = season(input) else {
            // The next fair may be hours away.
            self.fair = Fair::default();
            scene.set_tents(&[]);
            return;
        };
        let view = *scene.view();
        let ships = placed.iter();
        let ships = ships.map(|p| taken(&view, p, &input.view.ships[p.ship_idx]));
        let boxes = ships.chain([scene.rack_reach()]).collect();
        let tents = self
            .fair
            .tents(&view, scene.water(), boxes, season)
            .to_vec();
        scene.set_tents(&tents);
    }

    /// Takes the pictures of the skaters out at `input`'s moment, once `scene` has painted the
    /// tents they come from, all of them until [`Shown::keep`]. None where no picture is laid
    /// over the cells.
    pub(super) fn skate(&mut self, scene: &Scene, input: &ComposeInput) {
        if !self.on || scene.ice_shown() < ICE_FULL {
            return;
        }
        if let Some(season) = season(input) {
            let skaters = self.fair.skaters(season);
            self.join_ashore(&skaters);
        }
    }
}

#[cfg(test)]
impl super::Composer {
    /// How many tents stood in the last composed frame.
    pub(crate) fn tents_up(&self) -> usize {
        let scene = self.scene.as_ref();
        scene.map_or(0, |(_, scene)| scene.tents().len())
    }
}
