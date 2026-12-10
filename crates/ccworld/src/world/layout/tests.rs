mod moor;
mod queue;
mod spread;

use super::{ANCHORAGE, Area, CALM, FISHING, Layout, PIER, ROWS, Slot, URGENT};
use crate::world::fixed::{Fx, fx, hypot};
use crate::world::geo::{CX, CY, View, land};
use crate::world::shore::{BREAKWATER, WHARVES};

/// Every area with its slots, in number order.
const AREAS: [(Area, &[Slot]); 4] = [
    (Area::Fishing, &FISHING),
    (Area::Anchorage, &ANCHORAGE),
    (Area::Pier, &URGENT),
    (Area::Calm, &CALM),
];

/// The areas with room for a dozen ships, where no ship waits for another place.
const ROOMY: [(Area, &[Slot]); 2] = [(Area::Fishing, &FISHING), (Area::Anchorage, &ANCHORAGE)];

fn all_slots() -> Vec<(Area, Slot)> {
    let mut v = Vec::new();
    v.extend(CALM.iter().map(|&s| (Area::Calm, s)));
    v.extend(URGENT.iter().map(|&s| (Area::Pier, s)));
    v.extend(ANCHORAGE.iter().map(|&s| (Area::Anchorage, s)));
    v.extend(FISHING.iter().map(|&s| (Area::Fishing, s)));
    v
}

fn dist_to_centre(s: &Slot) -> Fx {
    hypot(s.x - CX, s.y - CY)
}

/// Distance from a slot to the nearest of 65 points along the segment.
fn dist_to_segment(s: &Slot, a: (Fx, Fx), b: (Fx, Fx)) -> Fx {
    (0..=64)
        .map(|i| {
            let px = a.0 + (b.0 - a.0) * i / 64;
            let py = a.1 + (b.1 - a.1) * i / 64;
            hypot(s.x - px, s.y - py)
        })
        .min()
        .unwrap_or(Fx::MAX)
}

#[test]
fn every_waterline_is_open_sea() {
    for (area, s) in all_slots() {
        for d in (-17..=17).step_by(2) {
            assert!(
                land(s.x + fx(d), s.y).is_none(),
                "{area:?} slot ({}, {}) has land at {d}",
                s.x / 256,
                s.y / 256
            );
        }
    }
}

#[test]
fn every_slot_is_on_screen_at_k1() {
    let v = View::new(1);
    for (area, s) in all_slots() {
        let (x, y) = v.to_screen(s.x, s.y);
        assert!((20..=252).contains(&x), "{area:?} x {x}");
        assert!((v.hz + 22..=v.h - 22).contains(&y), "{area:?} y {y}");
    }
}

#[test]
fn slots_of_one_area_keep_apart() {
    for (area, slots) in [
        (Area::Pier, &PIER[..]),
        (Area::Anchorage, &ANCHORAGE[..]),
        (Area::Fishing, &FISHING[..]),
    ] {
        let (mx, my) = if area == Area::Pier {
            (36, 14)
        } else {
            (40, 16)
        };
        for (i, a) in slots.iter().enumerate() {
            for b in &slots[i + 1..] {
                let apart = (a.x - b.x).abs() >= fx(mx) || (a.y - b.y).abs() >= fx(my);
                assert!(apart, "{area:?} slots {a:?} and {b:?} crowd");
            }
        }
    }
}

#[test]
fn every_slot_is_in_its_own_part_of_the_sea() {
    for s in &PIER {
        let wharf = WHARVES
            .iter()
            .map(|&(x0, x1, y)| dist_to_segment(s, (x0, y), (x1, y)));
        let mole = BREAKWATER
            .windows(2)
            .map(|w| dist_to_segment(s, w[0], w[1]));
        let near = wharf.chain(mole).min().unwrap_or(Fx::MAX);
        assert!(near <= fx(14), "berth {s:?} is {near} from the works");
    }
    for s in &ANCHORAGE {
        assert!(dist_to_centre(s) <= fx(140), "{s:?}");
    }
    for s in &FISHING {
        assert!(dist_to_centre(s) >= fx(160), "{s:?}");
    }
}

/// A hull is up to 34 units long, so a gap of 64 leaves at least 30 units of open water between
/// a stopped ship and a working one: three times the least gap of the layout ADR 0039 replaced.
#[test]
fn every_stopped_slot_lies_a_band_of_open_water_from_every_fishing_slot() {
    let gap = PIER
        .iter()
        .chain(&ANCHORAGE)
        .flat_map(|s| FISHING.iter().map(move |f| hypot(s.x - f.x, s.y - f.y)))
        .min()
        .unwrap_or(0);
    assert!(gap >= fx(64), "the least gap is {}", gap / 256);
}

#[test]
fn every_slot_lies_on_one_of_the_rows() {
    let rows: Vec<Fx> = ROWS.iter().map(|&y| fx(y)).collect();
    for (area, s) in all_slots() {
        assert!(rows.contains(&s.row), "{area:?} slot {s:?} is off the rows");
        // A berth stands where its hull meets the dock, a few units off the row the walk keys
        // count it in; every other slot stands on its row.
        let reach = if matches!(area, Area::Calm | Area::Pier) {
            fx(12)
        } else {
            0
        };
        assert!((s.y - s.row).abs() <= reach, "{area:?} slot {s:?}");
    }
    assert!(ROWS.windows(2).all(|w| w[1] - w[0] >= 48), "{ROWS:?}");
    for side in [-1, 1] {
        let mut ys: Vec<Fx> = FISHING
            .iter()
            .filter(|f| (f.x - CX).signum() == side)
            .map(|f| f.y)
            .collect();
        ys.sort_unstable();
        ys.dedup();
        assert_eq!(ys.len(), 3, "side {side}: {ys:?}");
    }
}

#[test]
fn ships_on_one_row_stand_a_hull_apart() {
    for (i, (_, a)) in all_slots().iter().enumerate() {
        for (_, b) in &all_slots()[i + 1..] {
            if a.y == b.y {
                assert!((a.x - b.x).abs() >= fx(40), "{a:?} and {b:?}");
            }
        }
    }
}

fn ids(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("ship-{i}")).collect()
}

fn call(layout: &mut Layout, ids: &[String], areas: &[Option<Area>]) -> Vec<Option<Slot>> {
    let ships: Vec<(&str, Option<Area>)> = ids
        .iter()
        .zip(areas)
        .map(|(id, a)| (id.as_str(), *a))
        .collect();
    layout.place(&ships)
}

#[test]
fn a_new_ship_takes_the_lowest_free_number_whatever_its_id() {
    for (area, table) in AREAS {
        for id in ["a", "b", "ship-7"] {
            let got = Layout::new().place(&[(id, Some(area))]);
            assert_eq!(got, vec![Some(table[0])], "{area:?} {id}");
        }
    }
}

#[test]
fn same_call_twice_gives_the_same_slots() {
    let ids = ids(3);
    let areas = [Some(Area::Fishing), Some(Area::Anchorage), Some(Area::Pier)];
    let mut l = Layout::new();
    let first = call(&mut l, &ids, &areas);
    assert!(first.iter().all(Option::is_some));
    assert_eq!(call(&mut l, &ids, &areas), first);
}

#[test]
fn a_ship_leaving_an_area_is_replaced_by_the_highest_number_alone() {
    for (area, table) in ROOMY {
        let ids = ids(5);
        let mut l = Layout::new();
        let mut areas = vec![Some(area); 5];
        let first = call(&mut l, &ids, &areas);
        areas[1] = Some(if area == Area::Fishing {
            Area::Anchorage
        } else {
            Area::Fishing
        });
        let after = call(&mut l, &ids, &areas);
        assert_eq!(after[0], first[0], "{area:?}");
        assert_eq!(after[2..4], first[2..4], "{area:?}");
        assert_eq!(after[4], Some(table[1]), "{area:?}");
    }
}

#[test]
fn dropping_and_re_adding_changes_only_that_ship() {
    let ids = ids(3);
    let mut l = Layout::new();
    let a = [Some(Area::Anchorage); 3];
    let first = call(&mut l, &ids, &a);
    let _ = call(&mut l, &ids[..2], &a[..2]);
    let again = call(&mut l, &ids, &a);
    assert_eq!(again[..2], first[..2]);
}

#[test]
fn a_returning_ship_takes_the_next_number() {
    let ids = ids(3);
    let mut l = Layout::new();
    let a = [Some(Area::Anchorage); 3];
    let _ = call(&mut l, &ids, &a);
    let _ = call(&mut l, &ids[1..], &a[1..]);
    let again = call(&mut l, &ids, &a);
    assert_eq!(
        again,
        [Some(ANCHORAGE[2]), Some(ANCHORAGE[1]), Some(ANCHORAGE[0])]
    );
}

#[test]
fn a_ship_at_sea_stays_put_when_a_lower_one_leaves_unless_it_is_the_highest() {
    let ids = ids(6);
    let mut l = Layout::new();
    let a = [Some(Area::Fishing); 6];
    let first = call(&mut l, &ids, &a);
    let after = call(&mut l, &ids[1..], &a[1..]);
    assert_eq!(after[..4], first[1..5]);
    assert_eq!(after[4], first[0]);
}

#[test]
fn an_arrival_takes_the_freed_number_and_nobody_else_moves() {
    for (area, table) in ROOMY {
        let ids = ids(5);
        let mut l = Layout::new();
        let a = [Some(area); 5];
        let first = call(&mut l, &ids[..4], &a[..4]);
        // The second ship goes as a fifth arrives.
        let rest: Vec<String> = [0, 2, 3, 4].map(|i: usize| ids[i].clone()).to_vec();
        let after = call(&mut l, &rest, &a[..4]);
        assert_eq!(after[0], first[0], "{area:?}");
        assert_eq!(after[1..3], first[2..4], "{area:?}");
        assert_eq!(after[3], Some(table[1]), "{area:?}");
    }
}

#[test]
fn ships_leaving_together_are_replaced_from_the_top_into_the_lowest_gaps() {
    for (area, table) in ROOMY {
        let ids = ids(6);
        let mut l = Layout::new();
        let _ = call(&mut l, &ids, &[Some(area); 6]);
        // Numbers 0 and 2 leave: 5 takes 0, 4 takes 2, and 1 and 3 stay.
        let rest: Vec<String> = [1, 3, 4, 5].map(|i: usize| ids[i].clone()).to_vec();
        let after = call(&mut l, &rest, &[Some(area); 4]);
        let want = [table[1], table[3], table[2], table[0]].map(Some);
        assert_eq!(after, want, "{area:?}");
    }
}

#[test]
fn the_highest_number_leaving_moves_nobody() {
    let ids = ids(4);
    let mut l = Layout::new();
    let a = [Some(Area::Anchorage); 4];
    let first = call(&mut l, &ids, &a);
    let after = call(&mut l, &ids[..3], &a[..3]);
    assert_eq!(after, first[..3]);
}

#[test]
fn a_ship_with_no_area_takes_a_gap_when_it_is_the_highest() {
    let ids = ids(3);
    let mut l = Layout::new();
    let _ = call(&mut l, &ids, &[Some(Area::Anchorage); 3]);
    // The first goes to sea; the last has errored, so it wants no area of its own.
    let after = call(
        &mut l,
        &ids,
        &[Some(Area::Fishing), Some(Area::Anchorage), None],
    );
    assert_eq!(after[1..], [Some(ANCHORAGE[1]), Some(ANCHORAGE[0])]);
}

#[test]
fn a_ship_that_found_the_fishing_grounds_full_gets_the_slot_that_frees() {
    let ids = ids(13);
    let mut l = Layout::new();
    let a = [Some(Area::Fishing); 13];
    let first = call(&mut l, &ids, &a);
    assert_eq!(first[12], None);
    let after = call(&mut l, &ids[1..], &a[1..]);
    assert_eq!(after[11], Some(FISHING[0]));
    assert_eq!(after[..11], first[1..12]);
}

#[test]
fn consecutive_numbers_lie_on_opposite_sides_of_the_island() {
    // The calm dock lies along one breakwater, mostly east of the island's middle: its numbers
    // are spread along the dock instead (`calm_numbers_spread_along_the_dock`).
    for (area, table) in AREAS.iter().copied().filter(|a| a.0 != Area::Calm) {
        let pairs = if area == Area::Pier { 1 } else { 4 };
        for (i, w) in table.chunks(2).take(pairs).enumerate() {
            assert_ne!(w[0].x < CX, w[1].x < CX, "{area:?} {w:?}");
            // The fifth and sixth working ships take the north row on both sides and the
            // seventh and eighth the south row, so the first six fill every side and row. Both
            // wharves lie north of the island's middle.
            let same_half = (area == Area::Fishing && i >= 2) || area == Area::Pier;
            let same = (w[0].y < CY) == (w[1].y < CY);
            assert_eq!(same, same_half, "{area:?} {w:?}");
        }
    }
}

#[test]
fn the_first_slot_of_an_area_is_the_nearest_the_island() {
    for (area, table) in AREAS {
        let nearest = table.iter().map(dist_to_centre).min();
        assert_eq!(Some(dist_to_centre(&table[0])), nearest, "{area:?}");
    }
}

#[test]
fn a_released_slot_can_be_taken_by_a_newcomer() {
    let ids = ids(13);
    let mut l = Layout::new();
    let areas = [Some(Area::Anchorage); 13];
    let _ = call(&mut l, &ids[..12], &areas[..12]);
    // The first ship leaves; the thirteenth takes the only free slot.
    let got = call(&mut l, &ids[1..], &areas[1..]);
    assert!(got.iter().all(Option::is_some));
}

#[test]
fn areas_never_mix() {
    let ids = ids(12);
    let mut areas = vec![Some(Area::Fishing); 3];
    areas.extend(vec![Some(Area::Anchorage); 9]);
    let got = call(&mut Layout::new(), &ids, &areas);
    for (i, s) in got.iter().enumerate() {
        let s = s.unwrap_or(PIER[0]);
        let table: &[Slot] = if i < 3 { &FISHING } else { &ANCHORAGE };
        assert!(table.contains(&s), "ship {i}");
    }
}

#[test]
fn a_dock_holds_its_berths_and_the_ships_that_do_not_fit_wait_in_the_anchorage() {
    for (area, table) in [(Area::Pier, &URGENT[..]), (Area::Calm, &CALM[..])] {
        let n = table.len() + 3;
        let ids = ids(n);
        let got = call(&mut Layout::new(), &ids, &vec![Some(area); n]);
        let (berthed, waiting) = got.split_at(table.len());
        assert_eq!(berthed, table.iter().map(|&s| Some(s)).collect::<Vec<_>>());
        let wait: Vec<Option<Slot>> = ANCHORAGE[..3].iter().map(|&s| Some(s)).collect();
        assert_eq!(waiting, wait, "{area:?}");
    }
}

#[test]
fn twelve_anchorage_ships_fit_and_a_thirteenth_does_not() {
    let ids = ids(13);
    let areas = [Some(Area::Anchorage); 13];
    let got = call(&mut Layout::new(), &ids, &areas);
    assert_eq!(got.iter().flatten().count(), 12);
    assert_eq!(got[12], None);
    let twelve = call(&mut Layout::new(), &ids[..12], &areas[..12]);
    assert!(twelve.iter().all(Option::is_some));
}

#[test]
fn a_ship_with_no_area_keeps_its_slot_and_a_new_one_anchors() {
    let ids = ids(2);
    let mut l = Layout::new();
    let first = call(&mut l, &ids[..1], &[Some(Area::Pier)]);
    let got = call(&mut l, &ids, &[None, None]);
    assert_eq!(got[0], first[0]);
    assert!(ANCHORAGE.contains(&got[1].unwrap_or(PIER[0])));
}

#[test]
fn a_moved_ship_with_no_free_slot_is_unplaced_and_frees_its_old_one() {
    let ids = ids(13);
    let mut l = Layout::new();
    let mut areas = vec![Some(Area::Fishing); 12];
    areas.push(Some(Area::Anchorage));
    let first = call(&mut l, &ids, &areas);
    assert!(first.iter().all(Option::is_some));
    // The anchorage ship moves to the full fishing grounds: nothing is free, so it is not placed.
    areas[12] = Some(Area::Fishing);
    assert_eq!(call(&mut l, &ids, &areas)[12], None);
    assert_eq!(l.held(&ids[12]), None);
}

#[test]
fn held_says_which_area_and_number_an_id_holds_and_none_for_a_stranger() {
    let mut l = Layout::new();
    assert_eq!(l.held("a"), None);
    l.place(&[("a", Some(Area::Pier)), ("b", Some(Area::Fishing))]);
    assert_eq!(l.held("a"), Some((Area::Pier, 0)));
    assert_eq!(l.held("b"), Some((Area::Fishing, 0)));
    assert_eq!(l.held("c"), None);
    l.place(&[("b", Some(Area::Fishing))]);
    assert_eq!(l.held("a"), None);
}

#[test]
fn the_default_layout_is_empty() {
    let mut l = Layout::default();
    assert_eq!(l.place(&[]), Vec::<Option<Slot>>::new());
}
