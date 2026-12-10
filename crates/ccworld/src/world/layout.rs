//! Where ships lie: fixed, numbered slots in each area of the scene, and which ship holds
//! which. The first n numbers of an area lie spread round the island, and its n ships hold
//! them with no gap, at the cost of at most one ship moving for each that leaves.
//!
//! An area's slots never spill into another area; a ship with no free slot is not placed. In a
//! window bigger than 136 x 40 the fishing slots move out into the extra water (`Spread`) and
//! the first six working ships take the slots nearest the side edges; the berths and the
//! anchorage stay beside the island.
//!
//! Must not know: sessions, files, cells.

#[cfg(test)]
mod edge_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod view_tests;

use std::collections::{BTreeMap, BTreeSet};

use super::fixed::{Fx, fx};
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
/// side, beyond a band of open water from every berth and anchorage slot. The first six numbers
/// take the inner column of every side and row, so up to six working ships never lie side by
/// side: middle east, south west, middle west, south east, north east, north west. In a window
/// bigger than 136 x 40 they take the outer column instead (`fishing_slots`). East leads
/// because the harbour's mouth faces it, so the first ship at sea has the shortest sail in.
/// The outer column follows: south west, south east, middle east, middle west, north east,
/// north west. The south has four slots to the north's eight, so the last three numbers are
/// all north.
pub const FISHING: [Slot; 12] = [
    slot(308, ROWS[1], true, false),
    slot(-36, ROWS[3], false, false),
    slot(-36, ROWS[1], false, false),
    slot(308, ROWS[3], true, false),
    slot(308, ROWS[0], true, true),
    slot(-36, ROWS[0], false, true),
    slot(-86, ROWS[3], false, false),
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

/// How far inside the left or right edge of the picture the outer column of fishing slots
/// lies once the window is wide enough to move it, in world units. A ship with the fleet's six
/// dories out, their glow and sway included, reaches 33 pixels (64 units) to either side of its
/// middle; 68 leaves two pixels for rounding. At 136 x 40 the outer column lies 40 units inside
/// the edge, so it stays put until the window shows 28 more units on each side.
const EDGE_ROOM: i32 = 68;

/// How far the middle of a fishing slot lies from the island's middle across, at most: the
/// outer column's, at 136 x 40.
fn outer_reach() -> Fx {
    FISHING.iter().map(|s| (s.x - CX).abs()).max().unwrap_or(0)
}

/// The most a fishing slot moves with `spread`. Across, the outer column moves out until it
/// lies `EDGE_ROOM` inside the edge, never in, and the inner column half as far, so the two
/// columns of a side move apart. Down, the rows are stretched with the sea: the north row
/// moves up by `ey_up`, the south row down by `ey_down`, and a row between by the share of
/// both that its place between them gives, so every row keeps its distance from the sea's
/// edge in its own proportion.
fn full_move(slot: &Slot, spread: &Spread) -> (Fx, Fx) {
    let base_room = (CX - View::new(1).to_world(0, 0).0) - outer_reach();
    let outer = (spread.ex - (fx(EDGE_ROOM) - base_room)).max(0);
    let dx = if (slot.x - CX).abs() >= outer_reach() {
        outer
    } else {
        outer / 2
    };
    let (top, span) = (fx(ROWS[0]), fx(ROWS[3] - ROWS[0]));
    let stretch =
        i64::from(spread.ey_up + spread.ey_down) * i64::from(slot.row - top) / i64::from(span);
    let dy = i32::try_from(stretch).unwrap_or(0) - spread.ey_up;
    (if slot.x < CX { -dx } else { dx }, dy)
}

/// How many equal parts a move is cut into when it has to be shortened.
const MOVE_PARTS: i32 = 16;

/// The fishing slots in `view`, by number. In a window bigger than 136 x 40 each of the first
/// six numbers takes whichever slot of its side and row lies nearer the side edge
/// (`edge_first`), so up to six working ships lie as close to the edges as the move allows and
/// the next six inside them; at 136 x 40 and smaller they are `FISHING`. Where the slots lie is
/// `spread_slots`'s. A slot keeps its mirror, label side and row.
#[must_use]
pub fn fishing_slots(view: &View) -> [Slot; 12] {
    let mut slots = spread_slots(view);
    if Spread::of(view) != Spread::default() {
        edge_first(&mut slots);
    }
    slots
}

/// The fishing slots in `view` in `FISHING`'s order: each moves out as far as
/// `Spread::of(view)` and `full_move` say. The slots of one side and row (the two columns that share a row) are cut together:
/// if the whole move would land one of them on land, a skerry, an islet or the works
/// (`route::open_at`), the group keeps the furthest sixteenth of the move across at which
/// some sixteenth of the move down puts all of them on open water, and of those the furthest
/// down. The move across is the one kept whole first because it is what takes the ships to the
/// edges; the islets that close a slot lie in its row, below it. At 136 x 40 the slots are
/// `FISHING`. A slot keeps its mirror, label side and row.
fn spread_slots(view: &View) -> [Slot; 12] {
    let spread = Spread::of(view);
    let moved = |s: &Slot, (kx, ky): (i32, i32)| {
        let (dx, dy) = full_move(s, &spread);
        (s.x + dx * kx / MOVE_PARTS, s.y + dy * ky / MOVE_PARTS)
    };
    let parts = || {
        (0..=MOVE_PARTS)
            .rev()
            .flat_map(|kx| (0..=MOVE_PARTS).rev().map(move |ky| (kx, ky)))
    };
    FISHING.map(|base| {
        let group = || {
            FISHING
                .iter()
                .filter(|s| (s.x < CX) == (base.x < CX) && s.row == base.row)
        };
        let all_open = |k: (i32, i32)| {
            group().all(|s| {
                let (x, y) = moved(s, k);
                open_at(view, x, y)
            })
        };
        let k = parts().find(|&k| all_open(k)).unwrap_or((0, 0));
        let (x, y) = moved(&base, k);
        Slot { x, y, ..base }
    })
}

/// Gives each of the first six numbers the slot of its side and row that lies nearer the side
/// edge, and the number it shares that side and row with the other. The two slots of a group
/// differ only in where they lie, so only the numbers move.
fn edge_first(slots: &mut [Slot; 12]) {
    for first in 0..6 {
        let partner = (6..12).find(|&j| {
            (slots[j].x < CX) == (slots[first].x < CX) && slots[j].row == slots[first].row
        });
        if let Some(j) = partner
            && (slots[j].x - CX).abs() > (slots[first].x - CX).abs()
        {
            slots.swap(first, j);
        }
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

/// Which ship holds which slot.
#[derive(Clone, Debug)]
pub struct Layout {
    /// The area each known id is in, and the number of the slot it holds there.
    held: BTreeMap<String, (Area, usize)>,
    /// The view the fishing slots were made for, if any.
    view: Option<View>,
    /// The fishing slots of that view.
    fishing: [Slot; 12],
}

impl Default for Layout {
    fn default() -> Layout {
        Layout {
            held: BTreeMap::new(),
            view: None,
            fishing: FISHING,
        }
    }
}

impl Layout {
    /// An empty layout: no ship holds a slot.
    pub fn new() -> Layout {
        Layout::default()
    }

    /// Sets the view the ships are drawn in, which decides where the fishing slots lie; a
    /// ship keeps its number, so it keeps its place in the row and only its slot's position
    /// changes. The same view changes nothing.
    pub fn set_view(&mut self, view: &View) {
        if self.view != Some(*view) {
            self.view = Some(*view);
            self.fishing = fishing_slots(view);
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
            other => slots(other)[number],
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
