//! What the harbour tells the debug log about where ships lie: one line for each ship whose
//! slot changed in a frame. Only the short id, the area and the slot numbers are written.
//!
//! Must not know: files, terminal bytes, pixels.

use crate::debug::redact::short_id;
use crate::debug::{self, Level, field};
use crate::world::layout::{Area, Layout};

/// The area and slot number each of some ships holds, in the order asked.
pub(super) type Held = Vec<Option<(Area, usize)>>;

/// What `layout` holds for each of `ships`, which are asked of it by id.
pub(super) fn held(layout: &Layout, ships: &[(&str, Option<Area>)]) -> Held {
    ships.iter().map(|&(id, _)| layout.held(id)).collect()
}

/// The name of an area, for the log.
fn area_name(area: Area) -> &'static str {
    match area {
        Area::Fishing => "fishing",
        Area::Anchorage => "anchorage",
        Area::Pier => "pier",
        Area::Calm => "calm",
    }
}

/// How a held slot reads in a line: `area/number`, or `none`.
fn slot_text(held: Option<(Area, usize)>) -> String {
    held.map_or_else(
        || "none".to_string(),
        |(area, number)| format!("{}/{number}", area_name(area)),
    )
}

/// Writes one line for each of `ships` whose slot differs between `before` and `after`.
pub(super) fn report(ships: &[(&str, Option<Area>)], before: &Held, after: &Held) {
    for ((&(id, _), was), now) in ships.iter().zip(before).zip(after) {
        if was != now {
            debug::log(Level::Debug, "layout", "slot", || {
                vec![
                    field("id", short_id(id)),
                    field("from", slot_text(*was)),
                    field("to", slot_text(*now)),
                ]
            });
        }
    }
}

#[cfg(test)]
mod tests;
