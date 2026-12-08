use super::{ANCHORAGE, Area, FISHING, Layout, PIER, ROWS, Slot, fnv1a};
use crate::world::fixed::{Fx, fx, hypot};
use crate::world::geo::{CX, CY, View, land};
use crate::world::shore::{BREAKWATER, WHARVES};

fn all_slots() -> Vec<(Area, Slot)> {
    let mut v = Vec::new();
    v.extend(PIER.iter().map(|&s| (Area::Pier, s)));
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
        assert!(rows.contains(&s.y), "{area:?} slot {s:?} is off the rows");
    }
    assert!(ROWS.windows(2).all(|w| w[1] - w[0] >= 48), "{ROWS:?}");
    for side in [-1, 1] {
        let mut ys: Vec<Fx> = FISHING
            .iter()
            .filter(|f| (f.x - CX).signum() == side)
            .map(|f| f.y)
            .collect();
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
fn fnv1a_is_the_standard_hash() {
    assert_eq!(fnv1a(""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a("a"), 0xaf63_dc4c_8601_ec8c);
}

#[test]
fn a_new_id_starts_at_its_hash_slot() {
    let mut l = Layout::new();
    let got = l.place(&[("a", Some(Area::Anchorage))]);
    let start = usize::try_from(fnv1a("a") % 12).unwrap_or(0);
    assert_eq!(got, vec![Some(ANCHORAGE[start])]);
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
fn changing_one_area_moves_only_that_ship() {
    let ids = ids(3);
    let mut l = Layout::new();
    let a = [Some(Area::Anchorage); 3];
    let first = call(&mut l, &ids, &a);
    let b = [
        Some(Area::Anchorage),
        Some(Area::Pier),
        Some(Area::Anchorage),
    ];
    let second = call(&mut l, &ids, &b);
    assert_eq!(second[0], first[0]);
    assert_eq!(second[2], first[2]);
    assert!(PIER.contains(&second[1].unwrap_or(ANCHORAGE[0])));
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
fn eight_pier_ships_fill_the_pier_and_a_ninth_gets_none() {
    let ids = ids(9);
    let areas = vec![Some(Area::Pier); 9];
    let got = call(&mut Layout::new(), &ids, &areas);
    let placed: Vec<Slot> = got[..8].iter().flatten().copied().collect();
    assert_eq!(placed.len(), 8);
    assert!(placed.iter().all(|s| PIER.contains(s)));
    let distinct: Vec<Slot> = PIER
        .iter()
        .copied()
        .filter(|s| placed.contains(s))
        .collect();
    assert_eq!(distinct.len(), 8);
    assert_eq!(got[8], None);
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
    let ids = ids(9);
    let mut l = Layout::new();
    let mut areas = vec![Some(Area::Pier); 8];
    areas.push(Some(Area::Anchorage));
    let first = call(&mut l, &ids, &areas);
    assert!(first.iter().all(Option::is_some));
    // The anchorage ship moves to the full pier: nothing is free, so it is not placed.
    areas[8] = Some(Area::Pier);
    assert_eq!(call(&mut l, &ids, &areas)[8], None);
}

#[test]
fn the_default_layout_is_empty() {
    let mut l = Layout::default();
    assert_eq!(l.place(&[]), Vec::<Option<Slot>>::new());
}
