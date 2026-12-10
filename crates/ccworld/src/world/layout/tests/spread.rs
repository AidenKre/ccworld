//! Properties of slot numbering that must hold for every fleet: the first n slots of an area
//! lie evenly round the island, the held numbers have no gap, and a departure moves at most one
//! ship. Must not know: which slot has which number.

use std::collections::BTreeMap;

use super::super::{ANCHORAGE, Area, FISHING, Layout, Slot, URGENT};
use crate::world::geo::{CX, CY};

/// The areas whose numbers lie evenly round the island. The calm dock lies along the
/// breakwater instead.
const AREAS: [(Area, &[Slot]); 3] = [
    (Area::Fishing, &FISHING),
    (Area::Anchorage, &ANCHORAGE),
    (Area::Pier, &URGENT),
];

/// The areas where a ship holds the slot it is sent to, never one it waits for.
const PLAIN: [(Area, &[Slot]); 2] = [(Area::Fishing, &FISHING), (Area::Anchorage, &ANCHORAGE)];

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
        assert_eq!(forced, Vec::<usize>::new(), "{area:?}");
    }
}

#[test]
fn the_first_n_slots_of_an_area_lie_evenly_north_and_south() {
    // Both wharves lie north of the island's middle, so the urgent dock has no south to even.
    for (area, table) in PLAIN {
        let (avoidable, forced) = lopsided(table, |s| s.y < CY);
        // The sixth working ship takes the north row on the west side, so that six working
        // ships hold one slot of every side and row (issue #280): the north and middle rows
        // are both north of the island's middle.
        let uneven: &[usize] = if area == Area::Fishing { &[6] } else { &[] };
        assert_eq!(avoidable, uneven, "{area:?}");
        // The fishing grounds have eight slots north of the island's middle and four south.
        let want: &[usize] = if area == Area::Fishing {
            &[10, 11, 12]
        } else {
            &[]
        };
        assert_eq!(forced, want, "{area:?}");
    }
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

/// The number each placed ship holds, by id.
fn numbers(
    fleet: &[(&str, Option<Area>)],
    got: &[Option<Slot>],
) -> BTreeMap<String, (Area, usize)> {
    fleet
        .iter()
        .zip(got)
        .filter_map(|(&(id, area), &slot)| {
            let area = area?;
            let table = AREAS.iter().find(|a| a.0 == area)?.1;
            let number = table.iter().position(|&s| Some(s) == slot)?;
            Some((id.to_string(), (area, number)))
        })
        .collect()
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

#[test]
fn any_run_of_arrivals_and_departures_leaves_no_gap_and_moves_one_ship_a_departure() {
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
                areas[ship] = PLAIN.get(draws.below(3)).map(|a| a.0);
            }
            let fleet: Vec<(&str, Option<Area>)> = names
                .iter()
                .zip(&areas)
                .filter(|(_, a)| a.is_some())
                .map(|(id, &a)| (id.as_str(), a))
                .collect();
            let got = layout.place(&fleet);
            let after = numbers(&fleet, &got);
            let at = format!("seed {seed} tick {tick}");
            for (area, table) in PLAIN {
                let wanting = fleet.iter().filter(|s| s.1 == Some(area)).count();
                let mut held: Vec<usize> = after
                    .values()
                    .filter(|v| v.0 == area)
                    .map(|v| v.1)
                    .collect();
                held.sort_unstable();
                let want: Vec<usize> = (0..wanting.min(table.len())).collect();
                assert_eq!(held, want, "{at} {area:?}");
                check_tick(area, &before, &after, &at);
            }
            before = after;
        }
    }
}
