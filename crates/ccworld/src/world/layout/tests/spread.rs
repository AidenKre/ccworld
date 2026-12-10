//! Properties of slot numbering that must hold for every fleet: the first n slots of an area
//! lie evenly round the island, the held numbers have no gap, and a departure moves at most one
//! ship. Must not know: which slot has which number.

use std::collections::BTreeMap;

use super::super::{ANCHORAGE, Area, FISHING, Layout, PIER, Slot};
use crate::world::geo::{CX, CY};

const AREAS: [(Area, &[Slot]); 3] = [
    (Area::Fishing, &FISHING),
    (Area::Anchorage, &ANCHORAGE),
    (Area::Pier, &PIER),
];

/// Every n at which one half of `table` is more than one ahead of the other although the other
/// still has a free slot, or only because the other is full: (avoidable, forced). `half` says
/// which half a slot is in, and `None` for one on the line between them, which counts for
/// neither.
fn lopsided(table: &[Slot], half: impl Fn(&Slot) -> Option<bool>) -> (Vec<usize>, Vec<usize>) {
    let count =
        |slots: &[Slot], first: bool| slots.iter().filter(|s| half(s) == Some(first)).count();
    let (total, other_total) = (count(table, true), count(table, false));
    let (mut avoidable, mut forced) = (Vec::new(), Vec::new());
    for n in 1..=table.len() {
        let (a, b) = (count(&table[..n], true), count(&table[..n], false));
        if a.abs_diff(b) <= 1 {
            continue;
        }
        let short_is_full = if a < b { a == total } else { b == other_total };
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
        let (avoidable, forced) = lopsided(table, |s| (s.x != CX).then_some(s.x < CX));
        assert_eq!(avoidable, Vec::<usize>::new(), "{area:?}");
        // The pier has three berths west of the island's middle and five east of it; the
        // anchorage has six slots west, four east and two on the middle line.
        let want: &[usize] = match area {
            Area::Pier => &[8],
            Area::Anchorage => &[12],
            Area::Fishing => &[],
        };
        assert_eq!(forced, want, "{area:?}");
    }
}

#[test]
fn the_first_n_slots_of_an_area_lie_evenly_north_and_south() {
    for (area, table) in AREAS {
        let (avoidable, forced) = lopsided(table, |s| Some(s.y < CY));
        assert_eq!(avoidable, Vec::<usize>::new(), "{area:?}");
        // The fishing grounds have eight slots north of the island's middle and four south; the
        // anchorage five north and seven south.
        let want: &[usize] = match area {
            Area::Fishing => &[10, 11, 12],
            Area::Anchorage => &[12],
            Area::Pier => &[],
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
                areas[ship] = AREAS.get(draws.below(4)).map(|a| a.0);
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
            for (area, table) in AREAS {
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
