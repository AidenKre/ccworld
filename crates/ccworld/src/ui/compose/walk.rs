//! The cells the walk keys move over, as one frame shows them: each ship by the slot it holds.
//!
//! Must not know: files, terminal bytes, which key goes where.

use crate::model::types::FleetView;
use crate::ui::ships::{Placed, area_for};
use crate::world::geo::View;
use crate::world::layout::{Area, Layout};

/// A ship's id with the x and row y of its cell, in picture pixels.
type Cell = (String, i32, i32);

/// The cells of the `placed` ships that are `seen` in picture `pic`, and the cell of the
/// `selected` ship when it is not one of them: the slot it holds, else the last of the area it
/// lies in, or would lie in if it had a place.
pub(super) fn cells(
    view: &FleetView,
    selected: Option<&str>,
    placed: &[Placed],
    seen: &[bool],
    pic: &View,
    layout: &Layout,
) -> (Vec<Cell>, Option<Cell>) {
    let id_of = |p: &Placed| view.ships[p.ship_idx].id.as_str();
    let cell = |id: &str, (wx, wy)| {
        let (x, y) = pic.to_screen(wx, wy);
        (id.to_owned(), x, y)
    };
    let shown: Vec<Cell> = placed
        .iter()
        .zip(seen)
        .filter(|(_, seen)| **seen)
        .map(|(p, _)| cell(id_of(p), p.berth))
        .collect();
    let unshown = selected
        .filter(|id| !shown.iter().any(|c| c.0 == *id))
        .and_then(|id| {
            let ship = view.ships.iter().find(|s| s.id == id)?;
            let held = placed.iter().find(|p| id_of(p) == id);
            let berth = held.map_or_else(
                || {
                    let area = layout
                        .held(id)
                        .map(|(area, _)| area)
                        .or_else(|| area_for(&ship.activity))
                        .unwrap_or(Area::Anchorage);
                    let last = layout.last_slot(area);
                    (last.x, last.row)
                },
                |p| p.berth,
            );
            Some(cell(id, berth))
        });
    (shown, unshown)
}
