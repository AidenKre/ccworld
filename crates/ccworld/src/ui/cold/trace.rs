//! What the cold clock tells the debug log: a line when a ship's cache moves from warm to
//! freezing to cold or back. Only the short id, the band names and the amount are written.
//!
//! Must not know: files, terminal bytes, pixels.

use std::collections::BTreeMap;

use crate::debug::redact::short_id;
use crate::debug::{self, Level, field};
use crate::model::types::FleetView;
use crate::ui::ships::Placed;
use crate::world::crystal::FULL;

/// How far a ship's cache is along its way to cold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Band {
    /// Nothing is frozen yet.
    Warm,
    /// Some of the crystal has formed.
    Freezing,
    /// The cache has expired: the crystal is complete.
    Cold,
}

impl Band {
    /// The band a ship with `amount` of crystal is in.
    pub(super) fn of(amount: u16) -> Band {
        match amount {
            0 => Band::Warm,
            a if a < FULL => Band::Freezing,
            _ => Band::Cold,
        }
    }

    /// The name written in a line.
    pub(super) fn name(self) -> &'static str {
        match self {
            Band::Warm => "warm",
            Band::Freezing => "freezing",
            Band::Cold => "cold",
        }
    }
}

/// The band each ship was last seen in, so that a change can be told from a ship staying put.
#[derive(Debug, Default)]
pub struct Bands {
    /// The band by session id.
    seen: BTreeMap<String, Band>,
}

impl Bands {
    /// Writes a line for each ship in `placed` whose band changed since the last frame, with
    /// the crystal set. A ship first seen already freezing or cold says so; one first seen
    /// warm says nothing. Does nothing, and keeps nothing, while the log does not want it.
    pub fn note(&mut self, placed: &[Placed], view: &FleetView) {
        if !debug::enabled(Level::Debug) {
            return;
        }
        let mut now = BTreeMap::new();
        for p in placed {
            let Some(ship) = view.ships.get(p.ship_idx) else {
                continue;
            };
            let amount = p.draw.fx.cold;
            let band = Band::of(amount);
            let was = self.seen.get(&ship.id).copied();
            if was.unwrap_or(Band::Warm) != band {
                debug::log(Level::Debug, "cold", "band", || {
                    vec![
                        field("id", short_id(&ship.id)),
                        field("from", was.map_or("new", Band::name)),
                        field("to", band.name()),
                        field("amount", u64::from(amount)),
                    ]
                });
            }
            now.insert(ship.id.clone(), band);
        }
        self.seen = now;
    }
}

#[cfg(test)]
mod tests;
