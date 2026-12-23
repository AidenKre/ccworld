//! Properties of slot numbering that must hold for every fleet: the first n fishing and
//! anchorage slots lie evenly round the island, the held numbers have no gap, a ship waits for a
//! dock only while it is full, and a departure moves at most one ship. Must not know: which slot
//! has which number.

use std::collections::BTreeMap;

use super::super::{ANCHORAGE, Area, CALM, FISHING, Layout, PIER, Slot};
use crate::world::geo::{CX, CY};

const AREAS: [(Area, &[Slot]); 4] = [
    (Area::Fishing, &FISHING),
    (Area::Anchorage, &ANCHORAGE),
    (Area::Pier, &PIER),
    (Area::Calm, &CALM),
];

/// Every n at which one half of `table` is more than one ahead of the other although the other
/// still has a free slot, or only because the other is full: (avoidable, forced).
fn lopsided(table: &[Slot], first_half: impl Fn(&Slot) -> bool) -> (Vec<usize>, Vec<usize>) {
    let total = table.iter().filter(|s| first_half(s)).count();
    let (mut avoidable, mut forced) = (Vec::new(), Vec::new());
    for n in 1..=table.len() {
        let a = table[..n].iter().filter(|s| first_half(s)).count();
        let b = n - a;
        if a.abs_diff(b) <= 1 {
            continue;
        }
        let short_is_full = if a < b {
            a == total
        } else {
            b == table.len() - total
        };
        if short_is_full {
            forced.push(n);
        } else {
            avoidable.push(n);
        }
    }
    (avoidable, forced)
}

#[test]
fn the_first_n_slots_of_an_area_lie_evenly_west_and_east() {
    for (area, table) in AREAS {
        let (avoidable, forced) = lopsided(table, |s| s.x < CX);
        assert_eq!(avoidable, Vec::<usize>::new(), "{area:?}");
        // The gray dock has one column of berths west of the island's middle and two east.
        let want: &[usize] = if area == Area::Calm { &[6] } else { &[] };
        assert_eq!(forced, want, "{area:?}");
    }
}

#[test]
fn the_first_n_slots_of_an_area_lie_evenly_north_and_south() {
    // The docks fill one side of their dock first, and the anchorage its open north row: only
    // the fishing grounds spread north and south.
    let (avoidable, forced) = lopsided(&FISHING, |s| s.y < CY);
    // The sixth working ship takes the north row on the west side, so that six working ships
    // hold one slot of every side and row (issue #280): the north and middle rows are both
    // north of the island's middle.
    assert_eq!(avoidable, [6]);
    // The fishing grounds have eight slots north of the island's middle and four south.
    assert_eq!(forced, [10, 11, 12]);
}

/// A fixed stream of pseudo-random numbers, so a failing run is the same run next time.
struct Draws(u64);

impl Draws {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        usize::try_from((self.0 >> 33) % n as u64).unwrap_or(0)
    }
}

/// The ids of a run: more than any area holds, so areas fill up and ships wait.
fn names() -> Vec<String> {
    (0..16).map(|i| format!("ship-{i}")).collect()
}

/// The area and number each placed ship of `fleet` holds, by id.
fn numbers(layout: &Layout, fleet: &[(&str, Option<Area>)]) -> BTreeMap<String, (Area, usize)> {
    fleet
        .iter()
        .filter_map(|&(id, _)| Some((id.to_string(), layout.held(id)?)))
        .collect()
}

/// After a tick: each dock holds as many of the ships that want it as it has room for, and a
/// ship waits offshore only for a full dock; the anchorage holds as many of the ships left over
/// as it has room for.
fn check_docks(fleet: &[(&str, Option<Area>)], after: &BTreeMap<String, (Area, usize)>, at: &str) {
    let lies = |area: Area| after.values().filter(|v| v.0 == area).count();
    let mut left_over = fleet
        .iter()
        .filter(|s| s.1 == Some(Area::Anchorage))
        .count();
    for (dock, table) in [(Area::Pier, &PIER[..]), (Area::Calm, &CALM[..])] {
        let wanting = fleet.iter().filter(|s| s.1 == Some(dock)).count();
        assert_eq!(lies(dock), wanting.min(table.len()), "{at} {dock:?}");
        left_over += wanting.saturating_sub(table.len());
    }
    assert_eq!(
        lies(Area::Anchorage),
        left_over.min(ANCHORAGE.len()),
        "{at}"
    );
}

/// One tick of one area, from the numbers held `before` it and `after` it.
fn check_tick(
    area: Area,
    before: &BTreeMap<String, (Area, usize)>,
    after: &BTreeMap<String, (Area, usize)>,
    at: &str,
) {
    let stayed = |id: &String| after.get(id).is_some_and(|a| a.0 == area);
    let held = |m: &BTreeMap<String, (Area, usize)>| m.values().filter(|v| v.0 == area).count();
    let departed = before
        .iter()
        .filter(|(id, v)| v.0 == area && !stayed(id))
        .count();
    let arrived = after
        .iter()
        .filter(|(id, v)| v.0 == area && before.get(*id).is_none_or(|b| b.0 != area))
        .count();
    let mut moved = Vec::new();
    let mut kept = Vec::new();
    for (id, &(a, was)) in before {
        if a != area || !stayed(id) {
            continue;
        }
        let now = after[id].1;
        if now == was {
            kept.push(was);
        } else {
            moved.push((was, now));
        }
    }
    assert!(
        moved.len() <= departed.saturating_sub(arrived),
        "{at} {area:?}: {moved:?} moved for {departed} departures and {arrived} arrivals"
    );
    // Only the highest numbers move, and each into a lower one.
    for &(was, now) in &moved {
        assert!(now < was, "{at} {area:?}: {was} moved to {now}");
        assert!(
            kept.iter().all(|&k| k < was),
            "{at} {area:?}: {was} moved while {kept:?} stayed"
        );
        assert!(
            was >= held(after),
            "{at} {area:?}: {was} had no need to move"
        );
    }
}

/// The fishing grounds, which may have gaps: no number is held twice, and a ship that stayed
/// at sea holds the number it held.
fn check_at_sea(
    held: &[usize],
    before: &BTreeMap<String, (Area, usize)>,
    after: &BTreeMap<String, (Area, usize)>,
    at: &str,
) {
    assert!(held.windows(2).all(|w| w[0] < w[1]), "{at}: {held:?}");
    for (id, was) in before.iter().filter(|(_, v)| v.0 == Area::Fishing) {
        if let Some(now) = after.get(id).filter(|v| v.0 == Area::Fishing) {
            assert_eq!(now, was, "{at} {id}");
        }
    }
}

#[test]
fn any_run_of_arrivals_and_departures_keeps_the_docks_closed_up_and_moves_no_ship_at_sea() {
    let names = names();
    for seed in 0..40 {
        let mut draws = Draws(seed);
        let mut layout = Layout::new();
        let mut areas: Vec<Option<Area>> = vec![None; names.len()];
        let mut before = BTreeMap::new();
        // A third of the runs change one ship a tick, the rest several at once.
        let changes = 1 + usize::try_from(seed % 3).unwrap_or(0) * 2;
        for tick in 0..60 {
            for _ in 0..changes {
                let ship = draws.below(names.len());
                areas[ship] = AREAS.get(draws.below(AREAS.len() + 1)).map(|a| a.0);
            }
            let fleet: Vec<(&str, Option<Area>)> = names
                .iter()
                .zip(&areas)
                .filter(|(_, a)| a.is_some())
                .map(|(id, &a)| (id.as_str(), a))
                .collect();
            let got = layout.place(&fleet);
            let after = numbers(&layout, &fleet);
            let at = format!("seed {seed} tick {tick}");
            for (&(id, _), slot) in fleet.iter().zip(&got) {
                let held = after
                    .get(id)
                    .map(|&(area, n)| AREAS.iter().find(|a| a.0 == area).map(|a| a.1[n]));
                assert_eq!(held.flatten(), *slot, "{at} {id}");
            }
            check_docks(&fleet, &after, &at);
            for (area, _) in AREAS {
                let mut held: Vec<usize> = after
                    .values()
                    .filter(|v| v.0 == area)
                    .map(|v| v.1)
                    .collect();
                held.sort_unstable();
                if area == Area::Fishing {
                    check_at_sea(&held, &before, &after, &at);
                    continue;
                }
                let want: Vec<usize> = (0..held.len()).collect();
                assert_eq!(held, want, "{at} {area:?}");
                check_tick(area, &before, &after, &at);
            }
            before = after;
        }
    }
}
