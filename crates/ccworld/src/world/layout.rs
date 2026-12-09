//! Where ships lie: fixed, numbered slots in each area of the scene, and which ship holds
//! which. The first n numbers of an area lie spread round the island, and its n ships hold
//! them with no gap, at the cost of at most one ship moving for each that leaves.
//!
//! An area's slots never spill into another area; a ship with no free slot is not placed. In a
//! window bigger than 136 x 40 the fishing slots move out into the extra water (`Spread`); the
//! berths and the anchorage stay beside the island.
//!
//! Must not know: sessions, files, cells.

#[cfg(test)]
mod tests;
#[cfg(test)]
mod view_tests;

use std::collections::{BTreeMap, BTreeSet};

use super::fixed::{Fx, fx};
use super::geo::{CX, View};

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
    /// World y of the slot's row in `ROWS`, which no spread moves: the walk keys take slots of
    /// one row for one line of ships.
    pub row: Fx,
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
        row: fx(y),
    }
}

/// The berths, in number order. Numbers go round the island in turn (south-west, north-east,
/// south-east, north-west), inner berths first. Three berths lie west of the island's middle
/// and five east, so only the last number leaves the sides two apart.
pub const PIER: [Slot; 8] = [
    slot(116, ROWS[2], false, false),
    slot(200, ROWS[1], true, false),
    slot(157, ROWS[2], true, false),
    slot(75, ROWS[1], false, false),
    slot(198, ROWS[2], true, false),
    slot(34, ROWS[1], false, false),
    slot(238, ROWS[2], true, false),
    slot(240, ROWS[1], true, false),
];

/// The anchorage, one slot for every ship the scene can hold, in number order: north-west,
/// south-east, north-east, south-west in turn, from the middle outward.
pub const ANCHORAGE: [Slot; 12] = [
    slot(116, ROWS[0], false, true),
    slot(157, ROWS[3], true, false),
    slot(157, ROWS[0], true, true),
    slot(116, ROWS[3], false, false),
    slot(75, ROWS[0], false, true),
    slot(198, ROWS[3], true, false),
    slot(198, ROWS[0], true, true),
    slot(75, ROWS[3], false, false),
    slot(34, ROWS[0], false, true),
    slot(238, ROWS[3], true, false),
    slot(238, ROWS[0], true, true),
    slot(34, ROWS[3], false, false),
];

/// The fishing grounds, out at sea on both sides of the island, in number order: two columns a
/// side, beyond a band of open water from every berth and anchorage slot. Numbers go north-east,
/// south-west, north-west, south-east in turn; east leads because the harbour's mouth faces it,
/// so the first ship at sea has the shortest sail in. The south has four slots to the north's
/// eight, so the last three numbers are all north.
pub const FISHING: [Slot; 12] = [
    slot(308, ROWS[1], true, false),
    slot(-36, ROWS[3], false, false),
    slot(-36, ROWS[1], false, false),
    slot(308, ROWS[3], true, false),
    slot(308, ROWS[0], true, true),
    slot(-86, ROWS[3], false, false),
    slot(-36, ROWS[0], false, true),
    slot(358, ROWS[3], true, false),
    slot(358, ROWS[1], true, false),
    slot(-86, ROWS[1], false, false),
    slot(358, ROWS[0], true, true),
    slot(-86, ROWS[0], false, true),
];

/// How far the fishing slots move out in a window bigger than 136 x 40, in world units: the
/// extra visible half-width, and the extra sea above and below the sea of the 136 x 40 view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spread {
    /// The extra visible width on each side of the island.
    pub ex: Fx,
    /// The extra sea above the 136 x 40 sea.
    pub ey_up: Fx,
    /// The extra sea below the 136 x 40 sea.
    pub ey_down: Fx,
}

impl Spread {
    /// The spread of `view`: nothing at 136 x 40, never negative.
    #[must_use]
    pub fn of(view: &View) -> Spread {
        let base = View::new(1);
        let sea = |v: &View| (v.to_world(0, v.hz + 2).1, v.to_world(0, v.bottom - 2).1);
        let ((top, bottom), (top0, bottom0)) = (sea(view), sea(&base));
        Spread {
            ex: (base.to_world(0, 0).0 - view.to_world(0, 0).0).max(0),
            ey_up: (top0 - top).max(0),
            ey_down: (bottom - bottom0).max(0),
        }
    }
}

/// Slot `number` of `area` with `spread` applied: a fishing slot left of the island moves left
/// by half of `ex` and one right of it right by as much; one in the north row moves up by half
/// of `ey_up`, one in the south row down by half of `ey_down`. Berths and the anchorage stay.
pub(crate) fn slot_at(area: Area, number: usize, spread: &Spread) -> Slot {
    let s = slots(area)[number];
    if area != Area::Fishing {
        return s;
    }
    let dx = spread.ex / 2;
    let dy = if s.row == fx(ROWS[0]) {
        -spread.ey_up / 2
    } else if s.row == fx(ROWS[3]) {
        spread.ey_down / 2
    } else {
        0
    };
    Slot {
        x: if s.x < CX { s.x - dx } else { s.x + dx },
        y: s.y + dy,
        ..s
    }
}

/// The slots of one area in the 136 x 40 view.
fn slots(area: Area) -> &'static [Slot] {
    match area {
        Area::Fishing => &FISHING,
        Area::Anchorage => &ANCHORAGE,
        Area::Pier => &PIER,
    }
}

/// The last slot of `area` with `spread` applied, where a ship of that area with no slot is
/// taken to stand.
#[must_use]
pub fn last_slot(area: Area, spread: &Spread) -> Slot {
    slot_at(area, slots(area).len() - 1, spread)
}

/// Which ship holds which slot.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    /// The area each known id is in, and the number of the slot it holds there.
    held: BTreeMap<String, (Area, usize)>,
    /// How far the fishing slots lie out, for the window the ships are drawn in.
    spread: Spread,
}

impl Layout {
    /// An empty layout: no ship holds a slot.
    pub fn new() -> Layout {
        Layout::default()
    }

    /// Sets how far the fishing slots lie out; a ship keeps its number, so it keeps its place
    /// in the row and only its slot's position changes.
    pub fn set_spread(&mut self, spread: Spread) {
        self.spread = spread;
    }

    /// Slots for `ships` (id and wanted area), in the same order. `None` keeps the held area,
    /// or the anchorage for a new id. After the call the n ids holding a slot of an area hold
    /// its first n. Ids missing from the call, or sent elsewhere, release theirs first; then
    /// new, moved and waiting ids take the lowest free numbers in call order; then, while a
    /// gap remains, the highest number moves into the lowest gap. So no ship moves twice, and
    /// one that stays moves only for a departure no arrival made up for. An id with no free
    /// slot gets `None`.
    pub fn place(&mut self, ships: &[(&str, Option<Area>)]) -> Vec<Option<Slot>> {
        let wanted: Vec<(&str, Area)> = ships
            .iter()
            .map(|&(id, area)| {
                let held = self.held.get(id).map(|&(a, _)| a);
                (id, area.or(held).unwrap_or(Area::Anchorage))
            })
            .collect();
        // Releases before arrivals, so a newcomer can take any slot freed in the same call.
        self.held
            .retain(|id, held| wanted.contains(&(id.as_str(), held.0)));
        for &(id, area) in &wanted {
            if !self.held.contains_key(id)
                && let Some(number) = self.free_number(area)
            {
                self.held.insert(id.to_string(), (area, number));
            }
        }
        for area in [Area::Fishing, Area::Anchorage, Area::Pier] {
            self.fill_gaps(area);
        }
        wanted
            .iter()
            .map(|&(id, _)| self.held.get(id).map(|&(a, i)| slot_at(a, i, &self.spread)))
            .collect()
    }

    /// The numbers held in `area`.
    fn taken(&self, area: Area) -> BTreeSet<usize> {
        self.held
            .values()
            .filter(|&&(a, _)| a == area)
            .map(|&(_, i)| i)
            .collect()
    }

    /// The lowest number of `area` nobody holds.
    fn free_number(&self, area: Area) -> Option<usize> {
        let taken = self.taken(area);
        (0..slots(area).len()).find(|i| !taken.contains(i))
    }

    /// Moves the highest numbers of `area` down into its gaps, the highest into the lowest.
    fn fill_gaps(&mut self, area: Area) {
        let taken = self.taken(area);
        let gaps = (0..taken.len()).filter(|i| !taken.contains(i));
        for (&from, to) in taken.iter().rev().zip(gaps) {
            for held in self.held.values_mut() {
                if *held == (area, from) {
                    held.1 = to;
                }
            }
        }
    }
}
