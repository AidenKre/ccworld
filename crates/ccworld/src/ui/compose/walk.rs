//! Where the walk keys start from a selected ship that one frame does not show: the ships it
//! shows are walked from where they are drawn, so only this one needs a spot made up.
//!
//! Must not know: files, terminal bytes, which key goes where.

use super::Composer;
use crate::model::types::FleetView;
use crate::ui::ships::{Placed, area_for, seed_for};
use crate::world::geo::View;
use crate::world::layout::{Area, Layout};

/// A ship's id with an x and y in picture pixels.
type Spot = (String, i32, i32);

impl Composer {
    /// The ids of the sessions whose ships the last frame showed under way.
    pub(crate) fn sailing(&self) -> impl Iterator<Item = &str> {
        self.positions()
            .iter()
            .map(|p| p.0.as_str())
            .filter(|id| self.harbour.motion.is_sailing(seed_for(id)))
    }
}

/// The spot of the `selected` ship when `shown` (the ships the frame draws) does not hold it:
/// where the slot it holds lies in picture `pic`, else where the last slot of its zone in
/// `layout` does.
/// `None` when nothing is selected, the selected ship is shown, or it is no ship of `view`.
pub(super) fn unshown(
    view: &FleetView,
    selected: Option<&str>,
    placed: &[Placed],
    shown: &[Spot],
    (pic, layout): (&View, &Layout),
) -> Option<Spot> {
    let id = selected.filter(|id| !shown.iter().any(|c| c.0 == *id))?;
    let ship = view.ships.iter().find(|s| s.id == id)?;
    let held = placed.iter().find(|p| view.ships[p.ship_idx].id == id);
    let (wx, wy) = held.map_or_else(
        || {
            let zone = ship.activity.zone().map_or(Area::Anchorage, area_for);
            let last = layout.last_slot(zone);
            (last.x, last.y)
        },
        |p| p.berth,
    );
    let (x, y) = pic.to_screen(wx, wy);
    Some((id.to_owned(), x, y))
}
