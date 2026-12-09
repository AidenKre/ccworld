//! Where ships lie: fixed slots in each area of the scene, and which ship holds which. The
//! two stopped areas are queues numbered best berth first and kept filled from the front; at
//! sea a ship keeps its slot for as long as it stays there.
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

/// The berths, in the order they are filled: the row along the breakwater, nearest the
/// island's middle, then the row at the wharves. A row is filled from its inner berths east and
/// then west, so a ship moving up one number mostly moves one berth along.
pub const PIER: [Slot; 8] = [
    slot(116, ROWS[2], false, false),
    slot(157, ROWS[2], true, false),
    slot(198, ROWS[2], true, false),
    slot(238, ROWS[2], true, false),
    slot(200, ROWS[1], true, false),
    slot(240, ROWS[1], true, false),
    slot(75, ROWS[1], false, false),
    slot(34, ROWS[1], false, false),
];

/// The anchorage, one slot for every ship the scene can hold, in the order they are filled:
/// north of the island, which lies nearer its middle, then south. A row is filled as the
/// berths are: the middle pair, then east, then west.
pub const ANCHORAGE: [Slot; 12] = [
    slot(116, ROWS[0], false, true),
    slot(157, ROWS[0], true, true),
    slot(198, ROWS[0], true, true),
    slot(238, ROWS[0], true, true),
    slot(75, ROWS[0], false, true),
    slot(34, ROWS[0], false, true),
    slot(116, ROWS[3], false, false),
    slot(157, ROWS[3], true, false),
    slot(198, ROWS[3], true, false),
    slot(238, ROWS[3], true, false),
    slot(75, ROWS[3], false, false),
    slot(34, ROWS[3], false, false),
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

/// Which ship holds which slot.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    /// The slot index each known id holds, and the area it is in. In a stopped area the
    /// index is the ship's number in the queue.
    held: BTreeMap<String, (Area, usize)>,
}

impl Layout {
    /// An empty layout: no ship holds a slot.
    pub fn new() -> Layout {
        Layout::default()
    }

    /// Slots for `ships` (id and wanted area), in the same order. `None` keeps the held area,
    /// or the anchorage for a new id. After the call the n ids of a stopped area hold its first
    /// n slots: those that stay move up over the ones that left, keeping their order, and new
    /// or moved ids follow in call order. At sea an id keeps its slot while it stays there, and
    /// a new or moved one takes the first free slot, searching on from a hash of the id. An id
    /// with no free slot gets `None`. Ids missing from the call release their slots.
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
        self.close_up();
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

    /// Renumbers the holders of each stopped area from 0 in the order they stand in.
    fn close_up(&mut self) {
        for queue in [Area::Anchorage, Area::Pier] {
            let mut holders: Vec<&mut (Area, usize)> = self
                .held
                .values_mut()
                .filter(|(area, _)| *area == queue)
                .collect();
            holders.sort_unstable_by_key(|holder| holder.1);
            for (number, holder) in holders.into_iter().enumerate() {
                holder.1 = number;
            }
        }
    }

    /// The first slot of `area` nobody holds: from the front of a queue, and at sea
    /// searching on from the id's hash.
    fn free_slot(&self, id: &str, area: Area) -> Option<usize> {
        let len = slots(area).len();
        let used: BTreeSet<usize> = self
            .held
            .values()
            .filter(|&&(a, _)| a == area)
            .map(|&(_, i)| i)
            .collect();
        let start = match area {
            Area::Fishing => usize::try_from(fnv1a(id) % len as u64).unwrap_or(0),
            Area::Anchorage | Area::Pier => 0,
        };
        (0..len)
            .map(|k| (start + k) % len)
            .find(|i| !used.contains(i))
    }
}
