//! Where ships lie: fixed, numbered slots in each area of the scene, and which ship holds
//! which. The first n numbers of an area lie spread round the island, and its n ships hold
//! them with no gap, at the cost of at most one ship moving for each that leaves.
//!
//! An area's slots never spill into another area; a ship with no free slot is not placed. In a
//! window bigger than 136 x 40 the fishing slots move out into the extra water (`Spread`), and
//! the anchorage spreads out by half as much; the berths stay beside the island.
//!
//! Must not know: sessions, files, cells.

#[cfg(test)]
mod tests;
#[cfg(test)]
mod view_tests;

use std::collections::{BTreeMap, BTreeSet};

use super::fixed::{Fx, div, fx, hypot, mul};
use super::geo::{CX, View};
use super::route::open_at;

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

/// The anchorage, one slot for every ship the scene can hold, in number order, so that the first
/// n lie as far apart as the water allows. The first six stand three a row, north and south,
/// at the ends and the middle: north-east, south-west, north-west, south-east, then north and
/// south of the lighthouse. North-east leads because the first fishing slot and the berths
/// with the shortest sail lie east, so the first ship to stop has the shortest way in. The north row reaches out to x 34 and 238; the south row stops at 50
/// and 222 to keep clear of the first ships at sea, which lie south-west and north-east. The
/// next four split the gaps of the rows, north and south in turn and the north's wider gaps
/// first, and the last two lie in the open water west of the island, the only water beside it
/// that is neither pier nor fishing ground. The first of those two carries its label above, so
/// the two labels never need the rows just above the south row's masts.
pub const ANCHORAGE: [Slot; 12] = [
    slot(238, ROWS[0], true, true),
    slot(50, ROWS[3], false, false),
    slot(34, ROWS[0], false, true),
    slot(222, ROWS[3], true, false),
    slot(136, ROWS[0], false, true),
    slot(136, ROWS[3], true, false),
    slot(85, ROWS[0], false, true),
    slot(179, ROWS[3], true, false),
    slot(187, ROWS[0], true, true),
    slot(93, ROWS[3], false, false),
    slot(26, ROWS[2], false, true),
    slot(72, ROWS[2], false, false),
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

/// The most a fishing slot moves with `spread`: out by half of `ex`, and a north or south one
/// up or down by half of `ey_up` or `ey_down`; the middle rows do not move vertically.
fn full_move(slot: &Slot, spread: &Spread) -> (Fx, Fx) {
    let dx = spread.ex / 2;
    let dy = if slot.row == fx(ROWS[0]) {
        -spread.ey_up / 2
    } else if slot.row == fx(ROWS[3]) {
        spread.ey_down / 2
    } else {
        0
    };
    (if slot.x < CX { -dx } else { dx }, dy)
}

/// How many equal parts a move is cut into when it has to be shortened.
const MOVE_PARTS: i32 = 16;

/// The half-width of the anchorage's north and south rows at 136 x 40, in world units: the
/// outer slots lie this far west and east of the island's middle.
const ANCHOR_REACH: i32 = 102;

/// The least distance from an anchorage slot to a fishing slot, in `Fx`: a hull of up to 34
/// units and 30 units of open water.
const ANCHOR_BAND: Fx = fx(64);

/// The most an anchorage slot moves with `spread`: out from the island's middle by a quarter
/// of `ex` at `ANCHOR_REACH`, in proportion to its distance from the middle, and a north or
/// south one up or down by a quarter of `ey_up` or `ey_down`. A quarter is half the fishing
/// slots' move, so stopped ships keep clearly closer to the island than working ones.
fn anchor_move(slot: &Slot, spread: &Spread) -> (Fx, Fx) {
    let dx = mul(div(slot.x - CX, fx(ANCHOR_REACH)), spread.ex / 4);
    let dy = if slot.row == fx(ROWS[0]) {
        -spread.ey_up / 4
    } else if slot.row == fx(ROWS[3]) {
        spread.ey_down / 4
    } else {
        0
    };
    (dx, dy)
}

/// `table` moved for `view`: each slot by `step`, and the slots for which `group` holds make
/// the same share of their moves; if the whole of them would put one of the group where `free`
/// does not hold, the share is cut to the last sixteenth at which all of them are free. A slot
/// keeps its number, mirror, label side and row.
fn moved(
    table: &[Slot; 12],
    view: &View,
    step: fn(&Slot, &Spread) -> (Fx, Fx),
    group: fn(&Slot, &Slot) -> bool,
    free: &dyn Fn(Fx, Fx) -> bool,
) -> [Slot; 12] {
    let spread = Spread::of(view);
    let at = |s: &Slot, k: i32| {
        let (dx, dy) = step(s, &spread);
        (s.x + dx * k / MOVE_PARTS, s.y + dy * k / MOVE_PARTS)
    };
    table.map(|base| {
        let all_open = |k: i32| {
            table
                .iter()
                .filter(|s| group(s, &base))
                .all(|s| free(at(s, k).0, at(s, k).1))
        };
        let k = (0..=MOVE_PARTS).rev().find(|&k| all_open(k)).unwrap_or(0);
        let (x, y) = at(&base, k);
        Slot { x, y, ..base }
    })
}

/// The fishing slots in `view`: each moves out as far as `Spread::of(view)` says. The slots
/// of one side and row (the two columns that share a row) make the same move, so they stay
/// as far apart as they are at 136 x 40. A group's move is shortened where it would land one
/// of them on land, a skerry, an islet or the works (`route::open_at`). At 136 x 40 they are
/// `FISHING`.
#[must_use]
pub fn fishing_slots(view: &View) -> [Slot; 12] {
    let group = |s: &Slot, base: &Slot| (s.x < CX) == (base.x < CX) && s.row == base.row;
    moved(&FISHING, view, full_move, group, &|x, y| {
        open_at(view, x, y)
    })
}

/// The anchorage slots in `view`: each row spreads out from the island's middle and the north
/// and south rows move apart, by half as much as the fishing slots move (`anchor_move`). All
/// twelve make the same share of their moves, so no two come closer than at 136 x 40 and a
/// row stays evenly spaced. The share is shortened where it would land a slot on land or the
/// works, or within `ANCHOR_BAND` of a fishing slot of the same view, whose own move may have
/// been shortened. At 136 x 40 they are `ANCHORAGE`.
#[must_use]
pub fn anchorage_slots(view: &View) -> [Slot; 12] {
    let fishing = fishing_slots(view);
    let free = |x: Fx, y: Fx| {
        open_at(view, x, y)
            && fishing
                .iter()
                .all(|f| hypot(f.x - x, f.y - y) >= ANCHOR_BAND)
    };
    moved(&ANCHORAGE, view, anchor_move, |_, _| true, &free)
}

/// The slots of one area in the 136 x 40 view.
fn slots(area: Area) -> &'static [Slot] {
    match area {
        Area::Fishing => &FISHING,
        Area::Anchorage => &ANCHORAGE,
        Area::Pier => &PIER,
    }
}

/// Which ship holds which slot.
#[derive(Clone, Debug)]
pub struct Layout {
    /// The area each known id is in, and the number of the slot it holds there.
    held: BTreeMap<String, (Area, usize)>,
    /// The view the fishing slots were made for, if any.
    view: Option<View>,
    /// The fishing slots of that view.
    fishing: [Slot; 12],
    /// The anchorage slots of that view.
    anchorage: [Slot; 12],
}

impl Default for Layout {
    fn default() -> Layout {
        Layout {
            held: BTreeMap::new(),
            view: None,
            fishing: FISHING,
            anchorage: ANCHORAGE,
        }
    }
}

impl Layout {
    /// An empty layout: no ship holds a slot.
    pub fn new() -> Layout {
        Layout::default()
    }

    /// Sets the view the ships are drawn in, which decides where the fishing and anchorage
    /// slots lie; a ship keeps its number, so it keeps its place in the row and only its
    /// slot's position changes. The same view changes nothing.
    pub fn set_view(&mut self, view: &View) {
        if self.view != Some(*view) {
            self.view = Some(*view);
            self.fishing = fishing_slots(view);
            self.anchorage = anchorage_slots(view);
        }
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
            .map(|&(id, _)| self.held.get(id).map(|&(a, i)| self.slot(a, i)))
            .collect()
    }

    /// The last slot of `area` in the current view, where a ship of that area with no slot is
    /// taken to stand.
    #[must_use]
    pub fn last_slot(&self, area: Area) -> Slot {
        let number = slots(area).len() - 1;
        self.slot(area, number)
    }

    /// Slot `number` of `area` in the current view.
    fn slot(&self, area: Area, number: usize) -> Slot {
        match area {
            Area::Fishing => self.fishing[number],
            Area::Anchorage => self.anchorage[number],
            Area::Pier => PIER[number],
        }
    }

    /// The area and slot number `id` holds, or `None` when it holds none.
    pub fn held(&self, id: &str) -> Option<(Area, usize)> {
        self.held.get(id).copied()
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
