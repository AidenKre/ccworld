mod docks;
mod moor;
mod quadrants;
mod spread;

use super::{ANCHORAGE, Area, CALM, FISHING, Layout, PIER, ROWS, SOUTH_FISHING, Slot};
use crate::world::fixed::{Fx, fx, hypot};
use crate::world::geo::{CX, CY, View, land};
use crate::world::shore::{BREAKWATER, WHARVES};

/// Every area with its slots, in number order.
const AREAS: [(Area, &[Slot]); 4] = [
    (Area::Fishing, &FISHING),
    (Area::Anchorage, &ANCHORAGE),
    (Area::Pier, &PIER),
    (Area::Calm, &CALM),
];

fn all_slots() -> Vec<(Area, Slot)> {
    let mut v = Vec::new();
    v.extend(PIER.iter().map(|&s| (Area::Pier, s)));
    v.extend(CALM.iter().map(|&s| (Area::Calm, s)));
    v.extend(ANCHORAGE.iter().map(|&s| (Area::Anchorage, s)));
    v.extend(FISHING.iter().map(|&s| (Area::Fishing, s)));
    v
}

fn dist_to_centre(s: &Slot) -> Fx {
    hypot(s.x - CX, s.y - CY)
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
        (Area::Calm, &CALM[..]),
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

/// The dock straight north or south of `s`: the stretch of a wharf, or of the breakwater's
/// run along the south of the harbour, that spans its x, as that stretch's y.
fn dock_across(s: &Slot, docks: &[(Fx, Fx, Fx)]) -> Vec<Fx> {
    docks
        .iter()
        .filter(|&&(x0, x1, _)| (x0..=x1).contains(&s.x))
        .map(|&(_, _, y)| y)
        .collect()
}

/// The breakwater's run east along the south of the harbour, as (west x, east x, y).
fn mole_run() -> (Fx, Fx, Fx) {
    let east = BREAKWATER.last().copied().unwrap_or_default();
    (BREAKWATER[1].0, east.0, east.1)
}

#[test]
fn every_berth_lies_beside_its_own_dock_with_the_label_on_the_far_side() {
    for (table, own) in [(&PIER[..], WHARVES.to_vec()), (&CALM[..], vec![mole_run()])] {
        for s in table {
            let ys = dock_across(s, &own);
            assert_eq!(ys.len(), 1, "{s:?} lies beside one dock of its own");
            // A berth on the near side lies just north of its dock; one on the far side lies a
            // hull's height south of it.
            let below = s.y - ys[0];
            let near = s.label_above;
            assert_eq!(near, below < 0, "{s:?}");
            let gap = if near { -below } else { below };
            let room = if near { 2..=8 } else { 30..=42 };
            assert!(room.contains(&(gap / 256)), "{s:?} is {gap} from its dock");
        }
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
        .chain(&CALM)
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
        // A berth lies where its dock puts it; it counts in the row nearest its waterline.
        let nearest = rows.iter().min_by_key(|&&r| (r - s.y).abs());
        assert_eq!(nearest, Some(&s.row), "{area:?} slot {s:?}");
        // The south fishing slots lie north of their line, clear of the islets below it.
        let line = if area == Area::Fishing && s.row == fx(ROWS[3]) {
            fx(SOUTH_FISHING)
        } else {
            s.row
        };
        if !matches!(area, Area::Pier | Area::Calm) {
            assert_eq!(s.y, line, "{area:?} slot {s:?}");
        }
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
fn a_ship_leaving_a_dock_is_replaced_by_the_highest_number_and_one_at_sea_by_none() {
    for (area, table) in AREAS {
        let ids = ids(5);
        let mut l = Layout::new();
        let mut areas = vec![Some(area); 5];
        let first = call(&mut l, &ids, &areas);
        areas[1] = Some(if area == Area::Pier {
            Area::Fishing
        } else {
            Area::Pier
        });
        let after = call(&mut l, &ids, &areas);
        assert_eq!(after[0], first[0], "{area:?}");
        assert_eq!(after[2..4], first[2..4], "{area:?}");
        // At sea the highest stays where it is.
        let last = if area == Area::Fishing { 4 } else { 1 };
        assert_eq!(after[4], Some(table[last]), "{area:?}");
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
fn every_ship_at_sea_stays_put_when_a_lower_one_leaves() {
    let ids = ids(6);
    let mut l = Layout::new();
    let a = [Some(Area::Fishing); 6];
    let first = call(&mut l, &ids, &a);
    let after = call(&mut l, &ids[1..], &a[1..]);
    assert_eq!(after[..4], first[1..5]);
    assert_eq!(after[4], first[5]);
}

#[test]
fn an_arrival_takes_the_freed_number_and_nobody_else_moves() {
    for (area, table) in AREAS {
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
fn ships_leaving_together_are_replaced_from_the_top_at_a_dock_and_by_none_at_sea() {
    for (area, table) in AREAS {
        let ids = ids(6);
        let mut l = Layout::new();
        let _ = call(&mut l, &ids, &[Some(area); 6]);
        // Numbers 0 and 2 leave: 5 takes 0, 4 takes 2, and 1 and 3 stay.
        let rest: Vec<String> = [1, 3, 4, 5].map(|i: usize| ids[i].clone()).to_vec();
        let after = call(&mut l, &rest, &[Some(area); 4]);
        // At sea nobody moves into them.
        let want = if area == Area::Fishing {
            [table[1], table[3], table[4], table[5]]
        } else {
            [table[1], table[3], table[2], table[0]]
        };
        let want = want.map(Some);
        assert_eq!(after, want, "{area:?}");
    }
}

#[test]
fn the_highest_number_leaving_moves_nobody() {
    let ids = ids(4);
    let mut l = Layout::new();
    let a = [Some(Area::Pier); 4];
    let first = call(&mut l, &ids, &a);
    let after = call(&mut l, &ids[..3], &a[..3]);
    assert_eq!(after, first[..3]);
}

#[test]
fn a_ship_with_no_area_takes_a_gap_when_it_is_the_highest() {
    let ids = ids(3);
    let mut l = Layout::new();
    let _ = call(&mut l, &ids, &[Some(Area::Pier); 3]);
    // The first goes to sea; the last has errored, so it wants no area of its own.
    let after = call(&mut l, &ids, &[Some(Area::Fishing), Some(Area::Pier), None]);
    assert_eq!(after[1..], [Some(PIER[1]), Some(PIER[0])]);
}

#[test]
fn a_ship_that_found_the_pier_full_gets_the_berth_that_frees() {
    let ids = ids(5);
    let mut l = Layout::new();
    let a = [Some(Area::Pier); 5];
    let first = call(&mut l, &ids, &a);
    assert_eq!(first[4], Some(ANCHORAGE[0]));
    let after = call(&mut l, &ids[1..], &a[1..]);
    assert_eq!(after[3], Some(PIER[0]));
    assert_eq!(after[..3], first[1..4]);
}

#[test]
fn consecutive_numbers_lie_on_opposite_sides_of_the_island() {
    // The docks fill in their own order (`docks::the_docks_fill_in_the_order_of_the_picture`),
    // and the anchorage's north row before its south one.
    for (area, table) in [
        (Area::Fishing, &FISHING[..]),
        (Area::Anchorage, &ANCHORAGE[..]),
    ] {
        for (i, w) in table.chunks(2).take(4).enumerate() {
            assert_ne!(w[0].x < CX, w[1].x < CX, "{area:?} {w:?}");
            if area == Area::Anchorage {
                continue;
            }
            // The fifth and sixth working ships take the north row on both sides and the
            // seventh and eighth the south row, so the first six fill every side and row.
            let same_half = area == Area::Fishing && i >= 2;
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
    let ids = ids(16);
    let mut l = Layout::new();
    let areas = [Some(Area::Calm); 16];
    let _ = call(&mut l, &ids[..15], &areas[..15]);
    // The first ship leaves; the sixteenth takes the only free slot.
    let got = call(&mut l, &ids[1..], &areas[1..]);
    assert!(got.iter().all(Option::is_some));
}

#[test]
fn areas_never_mix() {
    let ids = ids(12);
    let mut areas = vec![Some(Area::Fishing); 3];
    areas.extend(vec![Some(Area::Calm); 5]);
    areas.extend(vec![Some(Area::Pier); 4]);
    let got = call(&mut Layout::new(), &ids, &areas);
    for (i, s) in got.iter().enumerate() {
        let s = s.unwrap_or(ANCHORAGE[0]);
        let table: &[Slot] = match i {
            0..3 => &FISHING,
            3..8 => &CALM,
            _ => &PIER,
        };
        assert!(table.contains(&s), "ship {i}");
    }
}

#[test]
fn four_pier_ships_fill_the_wooden_docks_nine_wait_and_a_fourteenth_gets_none() {
    let ids = ids(14);
    let areas = vec![Some(Area::Pier); 14];
    let got = call(&mut Layout::new(), &ids, &areas);
    assert_eq!(got[..4], PIER.map(Some));
    assert_eq!(got[4..13], ANCHORAGE.map(Some));
    assert_eq!(got[13], None);
}

#[test]
fn nine_anchorage_ships_fit_and_a_tenth_does_not() {
    let ids = ids(10);
    let areas = [Some(Area::Anchorage); 10];
    let got = call(&mut Layout::new(), &ids, &areas);
    assert_eq!(got[..9], ANCHORAGE.map(Some));
    assert_eq!(got[9], None);
}

#[test]
fn a_ship_with_no_area_keeps_its_slot_and_a_new_one_ties_up_at_the_gray_dock() {
    let ids = ids(2);
    let mut l = Layout::new();
    let first = call(&mut l, &ids[..1], &[Some(Area::Pier)]);
    let got = call(&mut l, &ids, &[None, None]);
    assert_eq!(got, [first[0], Some(CALM[0])]);
    assert_eq!(l.held(&ids[1]), Some((Area::Calm, 0)));
}

#[test]
fn a_moved_ship_with_no_free_slot_is_unplaced_and_frees_its_old_one() {
    let ids = ids(14);
    let mut l = Layout::new();
    let mut areas = vec![Some(Area::Pier); 13];
    areas.push(Some(Area::Fishing));
    let first = call(&mut l, &ids, &areas);
    assert!(first.iter().all(Option::is_some));
    // The working ship stops, blocked, with the wooden docks and the anchorage full: it is not
    // placed, and its fishing slot is free for the next.
    areas[13] = Some(Area::Pier);
    assert_eq!(call(&mut l, &ids, &areas)[13], None);
    assert_eq!(l.held(&ids[13]), None);
    let mut fleet: Vec<(&str, Option<Area>)> = ids
        .iter()
        .map(|id| (id.as_str(), Some(Area::Pier)))
        .collect();
    fleet.push(("next", Some(Area::Fishing)));
    assert_eq!(l.place(&fleet)[14], Some(FISHING[0]));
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
