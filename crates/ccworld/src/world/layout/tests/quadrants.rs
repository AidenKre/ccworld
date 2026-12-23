//! The fishing grounds as six quadrants: a working ship keeps to its own, and one that leaves
//! moves nobody else.

use super::*;

/// The slots of each quadrant in the 136 x 40 view, as numbers of `FISHING`.
const MIDDLE_EAST: [usize; 2] = [0, 8];
const SOUTH_WEST: [usize; 2] = [1, 6];
const MIDDLE_WEST: [usize; 2] = [2, 9];
const NORTH_WEST: [usize; 2] = [5, 11];

/// The ids of a fleet with where each wants to be, in view order.
#[derive(Default)]
struct Fleet {
    layout: Layout,
    ships: Vec<(String, Area)>,
}

impl Fleet {
    /// `n` ships, `ship-0` on, that start work together.
    fn at_sea(n: usize) -> Fleet {
        let mut fleet = Fleet::default();
        for id in ids(n) {
            fleet.ships.push((id, Area::Fishing));
        }
        fleet.place();
        fleet
    }

    fn place(&mut self) -> Vec<Option<Slot>> {
        let wanted: Vec<(&str, Option<Area>)> = self
            .ships
            .iter()
            .map(|(id, area)| (id.as_str(), Some(*area)))
            .collect();
        self.layout.place(&wanted)
    }

    /// Sends `id` to `area`, starting it if it is new, and places the fleet.
    fn send(&mut self, id: &str, area: Area) {
        match self.ships.iter_mut().find(|s| s.0 == id) {
            Some(s) => s.1 = area,
            None => self.ships.push((id.to_string(), area)),
        }
        self.place();
    }

    /// Takes `id` out of the view, and places the fleet.
    fn end(&mut self, id: &str) {
        self.ships.retain(|s| s.0 != id);
        self.place();
    }

    /// The fishing number `id` holds.
    fn number(&self, id: &str) -> Option<usize> {
        match self.layout.held(id) {
            Some((Area::Fishing, n)) => Some(n),
            _ => None,
        }
    }
}

#[test]
fn a_ship_back_from_a_dock_takes_the_slot_it_had() {
    for dock in [Area::Pier, Area::Calm] {
        let mut fleet = Fleet::at_sea(6);
        fleet.send("ship-2", dock);
        fleet.send("ship-2", Area::Fishing);
        assert_eq!(fleet.number("ship-2"), Some(2), "{dock:?}");
    }
}

#[test]
fn one_of_six_leaving_moves_none_of_the_other_five() {
    for gone in 0..6 {
        let id = format!("ship-{gone}");
        for docks in [true, false] {
            let mut fleet = Fleet::at_sea(6);
            if docks {
                fleet.send(&id, Area::Calm);
            } else {
                fleet.end(&id);
            }
            for other in (0..6).filter(|&n| n != gone) {
                let held = fleet.number(&format!("ship-{other}"));
                assert_eq!(held, Some(other), "{id} left, docks {docks}");
            }
        }
    }
}

#[test]
fn a_ship_whose_slot_was_taken_takes_the_other_of_its_quadrant() {
    let mut fleet = Fleet::at_sea(6);
    fleet.send("ship-1", Area::Calm);
    fleet.send("new-a", Area::Fishing);
    assert_eq!(fleet.number("new-a"), Some(SOUTH_WEST[0]));
    fleet.send("ship-1", Area::Fishing);
    assert_eq!(fleet.number("ship-1"), Some(SOUTH_WEST[1]));
}

#[test]
fn a_full_quadrant_sends_a_ship_to_the_nearest_with_room_and_then_the_next() {
    for (full, want) in [(false, MIDDLE_WEST[1]), (true, NORTH_WEST[1])] {
        let mut fleet = Fleet::at_sea(6);
        fleet.send("ship-1", Area::Calm);
        // Newcomers take the lowest free numbers: 1, 6, then 7, 8, 9.
        let newcomers = if full { 5 } else { 2 };
        for i in 0..newcomers {
            fleet.send(&format!("new-{i}"), Area::Fishing);
        }
        fleet.send("ship-1", Area::Fishing);
        assert_eq!(fleet.number("ship-1"), Some(want), "{full}");
    }
}

#[test]
fn the_quadrant_a_ship_was_sent_to_becomes_its_own() {
    let mut fleet = Fleet::at_sea(6);
    fleet.send("ship-1", Area::Calm);
    fleet.send("new-a", Area::Fishing);
    fleet.send("new-b", Area::Fishing);
    fleet.send("ship-1", Area::Fishing);
    // Its first quadrant has room again, and it goes back to its second.
    fleet.send("ship-1", Area::Pier);
    fleet.end("new-a");
    fleet.end("new-b");
    fleet.send("ship-1", Area::Fishing);
    assert_eq!(fleet.number("ship-1"), Some(MIDDLE_WEST[1]));
}

#[test]
fn twelve_ships_fill_every_quadrant_and_a_thirteenth_holds_nothing() {
    let mut fleet = Fleet::at_sea(13);
    let held: Vec<Option<usize>> = ids(12).iter().map(|id| fleet.number(id)).collect();
    assert_eq!(held, (0..12).map(Some).collect::<Vec<_>>());
    assert_eq!(fleet.layout.held("ship-12"), None);
    // The one berth that frees goes to it.
    fleet.send("ship-4", Area::Calm);
    assert_eq!(fleet.number("ship-12"), Some(4));
}

#[test]
fn a_ship_that_finds_every_quadrant_full_keeps_its_quadrant_for_later() {
    let mut fleet = Fleet::at_sea(12);
    fleet.send("ship-5", Area::Calm);
    fleet.send("new-a", Area::Fishing);
    fleet.send("ship-5", Area::Fishing);
    assert_eq!(fleet.layout.held("ship-5"), None);
    // Two berths free in one call: 0 is the lower number, 11 lies in ship-5's quadrant.
    fleet.ships.retain(|s| s.0 != "ship-0");
    fleet.send("ship-11", Area::Calm);
    assert_eq!(fleet.number("ship-5"), Some(NORTH_WEST[1]));
}

#[test]
fn an_id_that_vanishes_and_returns_counts_as_new() {
    let mut fleet = Fleet::at_sea(6);
    fleet.end("ship-0");
    fleet.end("ship-4");
    fleet.send("ship-4", Area::Fishing);
    assert_eq!(fleet.number("ship-4"), Some(MIDDLE_EAST[0]));
}

#[test]
fn a_resize_keeps_every_ship_in_its_quadrant() {
    let mut fleet = Fleet::at_sea(12);
    let before = fleet.place();
    fleet.layout.set_view(&View::sized(408, 120));
    let wide = fleet.place();
    for (n, (a, b)) in before.iter().zip(&wide).enumerate() {
        let (Some(a), Some(b)) = (a, b) else {
            panic!("ship {n} unplaced");
        };
        assert_eq!((a.x < CX, a.row), (b.x < CX, b.row), "ship {n}");
    }
    // A ship that leaves in one size and returns in another is back in its own.
    fleet.send("ship-2", Area::Calm);
    fleet.layout.set_view(&View::new(1));
    fleet.send("ship-2", Area::Fishing);
    assert_eq!(fleet.number("ship-2"), Some(MIDDLE_WEST[0]));
}
