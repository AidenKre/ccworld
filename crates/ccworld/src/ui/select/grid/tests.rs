//! Tests of the walk over every way the harbour fills, at the coarse window and a big one: each
//! key goes the way it points and to the nearest ship that way, every ship can be reached, no
//! key ends on the lighthouse, and the opposite key goes back.

use super::super::{Dir, Selection};
use super::nearest;
use crate::world::geo::View;
use crate::world::layout::{Area, Layout};
use crate::world::rng::Rng;

const DIRS: [Dir; 4] = [Dir::Left, Dir::Down, Dir::Up, Dir::Right];

/// One harbour as the walk keys see it: (id, x, y) of each ship where it is drawn.
struct Harbour {
    ships: Vec<(String, i32, i32)>,
}

/// A stop of the walk: a ship's id, or `None` for the lighthouse, which is no stop of it.
type Cell = Option<String>;

/// The selection on `cell`.
fn on(cell: &Cell) -> Selection {
    let mut s = Selection::default();
    match cell {
        Some(id) => s.pick(id),
        None => s.toggle_lighthouse(),
    }
    s
}

/// How far `to` lies from `from` along `dir` and across it.
fn along_across(from: (i32, i32), to: (i32, i32), dir: Dir) -> (i32, i32) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    match dir {
        Dir::Left => (-dx, dy.abs()),
        Dir::Right => (dx, dy.abs()),
        Dir::Up => (-dy, dx.abs()),
        Dir::Down => (dy, dx.abs()),
    }
}

impl Harbour {
    /// Where `key` goes from `cell`, which is never the lighthouse.
    fn step(&self, cell: &Cell, key: Dir) -> Cell {
        let mut s = on(cell);
        s.step_dir(key, &self.ships, None);
        assert!(
            !s.on_lighthouse(),
            "{key:?} from {cell:?} ended on the lighthouse"
        );
        s.get().map(str::to_owned)
    }

    /// The (x, y) of the ship `cell`.
    fn at(&self, cell: &Cell) -> (i32, i32) {
        let id = cell.as_ref().expect("a ship, not the lighthouse");
        let s = self.ships.iter().find(|s| &s.0 == id).expect("a ship");
        (s.1, s.2)
    }

    /// Every stop a key can end on: the ships.
    fn cells(&self) -> Vec<Cell> {
        self.ships.iter().map(|s| Some(s.0.clone())).collect()
    }

    /// Every ship reached from `start` by any run of the four keys.
    fn reached(&self, mut s: Selection, unberthed: Option<&(String, i32, i32)>) -> Vec<Cell> {
        let mut seen: Vec<Cell> = Vec::new();
        let mut queue = vec![s.clone()];
        while let Some(from) = queue.pop() {
            for key in DIRS {
                s = from.clone();
                s.forget_run();
                s.step_dir(key, &self.ships, unberthed);
                // With no ship in the picture the lighthouse stays as it is.
                let stays = self.ships.is_empty();
                assert!(
                    stays || !s.on_lighthouse(),
                    "{key:?} ended on the lighthouse"
                );
                let cell = s.get().map(str::to_owned);
                let known = self.cells().contains(&cell);
                if known && !seen.contains(&cell) {
                    seen.push(cell);
                    queue.push(s.clone());
                }
            }
        }
        seen
    }
}

/// The harbour of `pier`, `anchored` and `fishing` ships in their slots in `view`, at the
/// waterline of each slot in the picture's pixels.
fn harbour(view: &View, (pier, anchored, fishing): (usize, usize, usize)) -> Harbour {
    let wanted: Vec<(String, Option<Area>)> = [
        (Area::Pier, pier),
        (Area::Anchorage, anchored),
        (Area::Fishing, fishing),
    ]
    .into_iter()
    .flat_map(|(area, n)| (0..n).map(move |i| (format!("{area:?}{i}"), Some(area))))
    .collect();
    let by_id: Vec<(&str, Option<Area>)> = wanted.iter().map(|w| (w.0.as_str(), w.1)).collect();
    let mut layout = Layout::new();
    layout.set_view(view);
    let ships = layout
        .place(&by_id)
        .into_iter()
        .zip(&wanted)
        .map(|(slot, w)| {
            let slot = slot.expect("room for each");
            let (x, y) = view.to_screen(slot.x, slot.y);
            (w.0.clone(), x, y)
        })
        .collect();
    Harbour { ships }
}

/// Every filling at rest, by how many ships each area holds: 1 to 12 ships in all.
fn fillings() -> Vec<(usize, usize, usize)> {
    let mut out = Vec::new();
    for pier in 0..=8 {
        for anchored in 0..=12 {
            for fishing in 0..=12 {
                if (1..=12).contains(&(pier + anchored + fishing)) {
                    out.push((pier, anchored, fishing));
                }
            }
        }
    }
    out
}

/// Every harbour tried: each filling at rest in the coarse window, every fifth in a big one,
/// where the fishing grounds lie far out and their rows no longer line up with the pier's, then
/// harbours with ships missing, as when some are still off the picture.
fn harbours() -> Vec<Harbour> {
    let (coarse, big) = (View::new(1), View::sized(272, 80));
    let mut all: Vec<Harbour> = fillings().iter().map(|&f| harbour(&coarse, f)).collect();
    all.extend(fillings().iter().step_by(5).map(|&f| harbour(&big, f)));
    let mut rng = Rng::new(7);
    for _ in 0..300 {
        let mut some = harbour(&coarse, (4, 4, 4));
        some.ships.retain(|_| rng.below(2) == 0);
        all.push(some);
    }
    all
}

#[test]
fn every_key_goes_the_way_it_points_or_comes_round_from_the_far_edge() {
    let mut round = 0;
    for (n, h) in harbours().iter().enumerate() {
        for from in h.cells() {
            for key in DIRS {
                let to = h.step(&from, key);
                // A ship lies the way of the key when it is further along it and at most
                // twice as far across.
                let lies = |c: &Cell| {
                    let (along, across) = along_across(h.at(&from), h.at(c), key);
                    along > 0 && across <= 2 * along
                };
                let ahead = h.cells().iter().any(lies);
                // With two ships or more every key moves.
                assert_eq!(to == from, h.ships.len() == 1, "{n}: {key:?} from {from:?}");
                if to == from {
                    continue;
                }
                if ahead {
                    assert!(lies(&to), "{n}: {key:?} from {from:?} went to {to:?}");
                    continue;
                }
                round += 1;
                // Round from one pixel behind the rearmost ship, to the least along plus across.
                let measure = |c: &Cell| along_across(h.at(&from), h.at(c), key);
                let rear = h.cells().iter().map(|c| measure(c).0).min().unwrap_or(0);
                let cost = |c: &Cell| measure(c).0 - rear + 1 + measure(c).1;
                let best = h.cells().iter().filter(|c| **c != from).map(cost).min();
                assert_eq!(Some(cost(&to)), best, "{n}: {key:?} from {from:?}");
            }
        }
    }
    assert!(round > 1_000, "{round}");
}

#[test]
fn a_key_takes_the_nearest_ship_that_lies_more_that_way_than_sideways() {
    let mut in_cone = 0;
    for (n, h) in harbours().iter().enumerate() {
        for from in h.cells() {
            for key in DIRS {
                let to = h.step(&from, key);
                if to == from {
                    continue;
                }
                let measure = |c: &Cell| along_across(h.at(&from), h.at(c), key);
                let (along, across) = measure(&to);
                let cone: Vec<(i32, i32)> = h
                    .cells()
                    .iter()
                    .filter(|c| **c != from)
                    .map(measure)
                    .filter(|&(a, x)| a > 0 && x <= a)
                    .collect();
                if cone.is_empty() {
                    continue;
                }
                in_cone += 1;
                assert!(across <= along, "{n}: {key:?} from {from:?} left the cone");
                let best = cone.iter().map(|(a, x)| a + x).min();
                assert_eq!(Some(along + across), best, "{n}: {key:?} from {from:?}");
            }
        }
    }
    assert!(in_cone > 15_000, "{in_cone}");
}

#[test]
fn the_opposite_key_goes_back_to_the_ship_the_last_key_left() {
    let mut moved = 0;
    for (n, h) in harbours().iter().enumerate() {
        for from in h.cells() {
            for key in DIRS {
                let mut s = on(&from);
                s.step_dir(key, &h.ships, None);
                if s.get() == from.as_deref() {
                    continue;
                }
                moved += 1;
                s.step_dir(key.opposite(), &h.ships, None);
                assert_eq!(
                    s.get(),
                    from.as_deref(),
                    "{n}: {key:?} and back from {from:?}"
                );
            }
        }
    }
    assert!(moved > 15_000, "{moved}");
}

#[test]
fn every_ship_is_reachable_from_every_start_the_lighthouse_included() {
    for (n, h) in harbours().iter().enumerate() {
        let mut starts = h.cells();
        starts.push(None);
        for start in starts {
            let want = if h.ships.is_empty() {
                Vec::new()
            } else {
                h.cells()
            };
            let got = h.reached(on(&start), None);
            let missed: Vec<_> = want.iter().filter(|c| !got.contains(c)).collect();
            // One ship alone: nothing to walk to, and nothing to miss.
            let alone = h.ships.len() == 1 && start.is_some();
            assert!(
                alone || missed.is_empty(),
                "{n}: {start:?} misses {missed:?}"
            );
        }
    }
}

#[test]
fn a_selected_ship_with_no_slot_reaches_every_ship() {
    let view = View::new(1);
    let mut layout = Layout::new();
    layout.set_view(&view);
    for &filling in &fillings() {
        let h = harbour(&view, filling);
        // Where the composer says such a ship stands: the last slot of its area.
        for area in [Area::Pier, Area::Anchorage, Area::Fishing] {
            let slot = layout.last_slot(area);
            let (x, y) = view.to_screen(slot.x, slot.y);
            let ghost = ("ghost".to_string(), x, y);
            let got = h.reached(on(&Some("ghost".to_string())), Some(&ghost));
            let missed: Vec<_> = h.cells().into_iter().filter(|c| !got.contains(c)).collect();
            let alone = h.ships.len() == 1 && h.ships[0].2 == y && h.ships[0].1 == x;
            assert!(
                alone || missed.is_empty(),
                "{filling:?} {area:?}: {missed:?}"
            );
        }
    }
}

#[test]
fn up_and_down_from_a_working_ship_go_to_the_one_drawn_above_or_below_it() {
    // Four working ships, two blocked and six anchored: the second blocked ship lies in the
    // row between the east working ships, nearer in rows but further on the picture.
    for view in [View::new(1), View::sized(272, 80)] {
        let h = harbour(&view, (2, 6, 4));
        let id = |s: &str| Some(s.to_string());
        let (east_middle, east_south) = (id("Fishing0"), id("Fishing3"));
        assert_eq!(h.at(&east_middle).0, h.at(&east_south).0, "one column");
        assert_eq!(h.step(&east_middle, Dir::Down), east_south);
        assert_eq!(h.step(&east_south, Dir::Up), east_middle);
        let (west_middle, west_south) = (id("Fishing2"), id("Fishing1"));
        assert_eq!(h.step(&west_south, Dir::Up), west_middle);
        assert_eq!(h.step(&west_middle, Dir::Down), west_south);
    }
}

#[test]
fn nearest_on_the_spots_of_a_harbour_matches_the_walk_from_a_fresh_selection() {
    let mut rng = Rng::new(3);
    for h in harbours().iter().step_by(17) {
        let points: Vec<(i32, i32)> = h.ships.iter().map(|s| (s.1, s.2)).collect();
        for (i, from) in h.cells().iter().enumerate() {
            let key = DIRS[usize::try_from(rng.below(4)).unwrap_or(0)];
            let want = nearest(i, key, &points).map(|k| h.ships[k].0.clone());
            assert_eq!(want.or_else(|| from.clone()), h.step(from, key));
        }
    }
}

#[test]
fn ships_all_in_one_row_or_column_still_move_with_every_key() {
    for line in [[(0, 50), (30, 50), (90, 50)], [(50, 0), (50, 30), (50, 90)]] {
        let h = Harbour {
            ships: (0..3)
                .map(|i| (format!("s{i}"), line[i].0, line[i].1))
                .collect(),
        };
        let id = |i: usize| Some(format!("s{i}"));
        // Across the line a key comes round onto the line itself, to the nearest ship.
        let (back, on) = if line[0].1 == line[1].1 {
            (Dir::Up, Dir::Down)
        } else {
            (Dir::Left, Dir::Right)
        };
        for key in [back, on] {
            assert_eq!(h.step(&id(0), key), id(1), "{key:?}");
            assert_eq!(h.step(&id(2), key), id(1), "{key:?}");
            assert_eq!(h.step(&id(1), key), id(0), "{key:?}");
        }
    }
}

mod column;
mod reach;
