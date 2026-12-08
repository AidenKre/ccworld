//! Where ships lie: fixed slots in each area of the scene, and a sticky assignment of ships
//! to them, so a session keeps its spot while it stays in an area and snaps on a change.
//!
//! An area's slots never spill into another area; a ship with no free slot is not placed.
//!
//! Must not know: sessions, files, cells.

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use super::fixed::{Fx, fx};

/// Where a ship lies, by what it is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Area {
    /// Out at sea, away from the island: working.
    Fishing,
    /// Near the island: done or anchored.
    Anchorage,
    /// Tied up at the wharves and the breakwater: blocked.
    Pier,
}

/// One place a ship can lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    /// World x of the middle of the hull.
    pub x: Fx,
    /// World y of the waterline.
    pub y: Fx,
    /// Whether the ship is drawn facing the other way.
    pub mirror: bool,
    /// Whether its label sits above the hull instead of below.
    pub label_above: bool,
}

/// The world y of every slot's waterline, north to south. A ship and its label below fill 54
/// units, so ships of one row never stand on the labels of the row above; the north row
/// carries its labels above, in the sky, and lies 48 units above the next.
pub const ROWS: [i32; 4] = [17, 65, 119, 173];

/// A slot at whole world units.
const fn slot(x: i32, y: i32, mirror: bool, label_above: bool) -> Slot {
    Slot {
        x: fx(x),
        y: fx(y),
        mirror,
        label_above,
    }
}

/// The berths: by the two wharves on the island's flanks and along the breakwater.
pub const PIER: [Slot; 8] = [
    slot(34, ROWS[1], false, false),
    slot(75, ROWS[1], false, false),
    slot(200, ROWS[1], true, false),
    slot(240, ROWS[1], true, false),
    slot(116, ROWS[2], false, false),
    slot(157, ROWS[2], true, false),
    slot(198, ROWS[2], true, false),
    slot(238, ROWS[2], true, false),
];

/// The anchorage north and south of the island: one slot for every ship the scene can hold.
pub const ANCHORAGE: [Slot; 12] = [
    slot(34, ROWS[0], false, true),
    slot(75, ROWS[0], false, true),
    slot(116, ROWS[0], false, true),
    slot(157, ROWS[0], true, true),
    slot(198, ROWS[0], true, true),
    slot(238, ROWS[0], true, true),
    slot(34, ROWS[3], false, false),
    slot(75, ROWS[3], false, false),
    slot(116, ROWS[3], false, false),
    slot(157, ROWS[3], true, false),
    slot(198, ROWS[3], true, false),
    slot(238, ROWS[3], true, false),
];

/// The fishing grounds, out at sea on both sides of the island: two columns a side, beyond a
/// band of open water from every berth and anchorage slot.
pub const FISHING: [Slot; 12] = [
    slot(-86, ROWS[0], false, true),
    slot(-36, ROWS[0], false, true),
    slot(-86, ROWS[1], false, false),
    slot(-36, ROWS[1], false, false),
    slot(-86, ROWS[3], false, false),
    slot(-36, ROWS[3], false, false),
    slot(308, ROWS[0], true, true),
    slot(358, ROWS[0], true, true),
    slot(308, ROWS[1], true, false),
    slot(358, ROWS[1], true, false),
    slot(308, ROWS[3], true, false),
    slot(358, ROWS[3], true, false),
];

/// The slots of one area.
fn slots(area: Area) -> &'static [Slot] {
    match area {
        Area::Fishing => &FISHING,
        Area::Anchorage => &ANCHORAGE,
        Area::Pier => &PIER,
    }
}

/// The last berth of `area`, where a ship of that area with no berth is taken to stand.
#[must_use]
pub fn last_slot(area: Area) -> Slot {
    match area {
        Area::Fishing => FISHING[FISHING.len() - 1],
        Area::Anchorage => ANCHORAGE[ANCHORAGE.len() - 1],
        Area::Pier => PIER[PIER.len() - 1],
    }
}

/// FNV-1a over the bytes of an id: the same id starts its search at the same slot on every run.
fn fnv1a(id: &str) -> u64 {
    id.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The ships' sticky slot assignment.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    /// The slot index each known id holds, and the area it is in.
    held: BTreeMap<String, (Area, usize)>,
}

impl Layout {
    /// An empty layout: no ship holds a slot.
    pub fn new() -> Layout {
        Layout::default()
    }

    /// Slots for `ships` (id and wanted area), in the same order. `None` keeps the held area,
    /// or the anchorage for a new id. An id keeps its slot while its area is unchanged; a new
    /// or moved id takes the first free slot of its area, searching on from a hash of the id.
    /// An id with no free slot gets `None`. Ids missing from the call release their slots.
    pub fn place(&mut self, ships: &[(&str, Option<Area>)]) -> Vec<Option<Slot>> {
        let wanted: Vec<(&str, Area)> = ships
            .iter()
            .map(|&(id, area)| {
                let held = self.held.get(id).map(|&(a, _)| a);
                (id, area.or(held).unwrap_or(Area::Anchorage))
            })
            .collect();
        self.held
            .retain(|id, _| wanted.iter().any(|&(w, _)| w == id.as_str()));
        // Settled ships first, so a ship that moves can never take a slot another still holds.
        for &(id, area) in &wanted {
            if self.held.get(id).is_some_and(|&(a, _)| a != area) {
                self.held.remove(id);
            }
        }
        for &(id, area) in &wanted {
            if !self.held.contains_key(id)
                && let Some(i) = self.free_slot(id, area)
            {
                self.held.insert(id.to_string(), (area, i));
            }
        }
        wanted
            .iter()
            .map(|&(id, _)| self.held.get(id).map(|&(a, i)| slots(a)[i]))
            .collect()
    }

    /// The first slot of `area` nobody holds, searching on from the id's hash.
    fn free_slot(&self, id: &str, area: Area) -> Option<usize> {
        let len = slots(area).len();
        let used: BTreeSet<usize> = self
            .held
            .values()
            .filter(|&&(a, _)| a == area)
            .map(|&(_, i)| i)
            .collect();
        let start = usize::try_from(fnv1a(id) % len as u64).unwrap_or(0);
        (0..len)
            .map(|k| (start + k) % len)
            .find(|i| !used.contains(i))
    }
}
