//! Tests of the walk over every way the harbour fills: which cell each key goes to, that every
//! ship can be reached and no key ends on the lighthouse, and that keys undo each other where
//! the cells line up.

use std::collections::BTreeSet;

use super::super::{Dir, Selection};
use crate::world::layout::{Area, Layout};
use crate::world::rng::Rng;
use crate::world::scene::Scene;

const DIRS: [Dir; 4] = [Dir::Left, Dir::Down, Dir::Up, Dir::Right];

/// One harbour as the walk keys see it: (id, x, row y) of each ship.
struct Harbour {
    ships: Vec<(String, i32, i32)>,
}

/// A cell of the grid: a ship's id, or `None` for the lighthouse, which is no cell of it.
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

    /// Every cell a key can end on: the ships.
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

/// The harbour holding the slots the layout gives `pier`, `anchored` and `fishing` ships, in
/// the picture's pixels.
fn harbour(scene: &Scene, (pier, anchored, fishing): (usize, usize, usize)) -> Harbour {
    let wanted: Vec<(String, Option<Area>)> = [
        (Area::Pier, pier),
        (Area::Anchorage, anchored),
        (Area::Fishing, fishing),
    ]
    .into_iter()
    .flat_map(|(area, n)| (0..n).map(move |i| (format!("{area:?}{i}"), Some(area))))
    .collect();
    let by_id: Vec<(&str, Option<Area>)> = wanted.iter().map(|w| (w.0.as_str(), w.1)).collect();
    let ships = Layout::new()
        .place(&by_id)
        .into_iter()
        .zip(&wanted)
        .map(|(slot, w)| {
            let slot = slot.expect("room for each");
            let (x, y) = scene.view().to_screen(slot.x, slot.y);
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

/// Every harbour tried: each filling at rest, then harbours with ships missing from it, as when
/// some are still off the picture.
fn harbours() -> Vec<Harbour> {
    let scene = Scene::new(1);
    let mut all: Vec<Harbour> = fillings().iter().map(|&f| harbour(&scene, f)).collect();
    let mut rng = Rng::new(7);
    for _ in 0..300 {
        let mut some = harbour(&scene, (4, 4, 4));
        some.ships.retain(|_| rng.below(2) == 0);
        all.push(some);
    }
    all
}

/// The cells of the row of `cell`, west to east.
fn row_of(h: &Harbour, cell: &Cell) -> Vec<Cell> {
    let y = h.at(cell).1;
    let mut row: Vec<Cell> = h.cells().into_iter().filter(|c| h.at(c).1 == y).collect();
    row.sort_by_key(|c| h.at(c).0);
    row
}

#[test]
fn h_and_l_go_round_the_row_and_undo_each_other() {
    assert!(fillings().len() > 400);
    for (n, h) in harbours().iter().enumerate() {
        for from in h.cells() {
            let row = row_of(h, &from);
            let i = row.iter().position(|c| *c == from).expect("in its row");
            let east = &row[(i + 1) % row.len()];
            let west = &row[(i + row.len() - 1) % row.len()];
            assert_eq!(&h.step(&from, Dir::Right), east, "{n}: right of {from:?}");
            assert_eq!(&h.step(&from, Dir::Left), west, "{n}: left of {from:?}");
            assert_eq!(h.step(east, Dir::Left), from, "{n}: l then h from {from:?}");
        }
    }
}

#[test]
fn j_and_k_go_to_the_next_row_and_the_nearest_column() {
    for (n, h) in harbours().iter().enumerate() {
        let rows: Vec<i32> = h
            .cells()
            .iter()
            .map(|c| h.at(c).1)
            .collect::<BTreeSet<i32>>()
            .into_iter()
            .collect();
        for from in h.cells() {
            let (x, y) = h.at(&from);
            let i = rows.iter().position(|&r| r == y).expect("a row");
            for (key, step) in [(Dir::Down, 1), (Dir::Up, rows.len() - 1)] {
                let to = h.step(&from, key);
                if rows.len() == 1 {
                    assert_eq!(to, from, "{n}: one row");
                    continue;
                }
                let (tx, ty) = h.at(&to);
                assert_eq!(ty, rows[(i + step) % rows.len()], "{n}: {key:?} {from:?}");
                let best = row_of(h, &to)
                    .iter()
                    .map(|c| (h.at(c).0.abs_diff(x), h.at(c).0))
                    .min();
                assert_eq!(Some((tx.abs_diff(x), tx)), best, "{n}: {key:?} {from:?}");
            }
        }
    }
}

#[test]
fn j_and_k_undo_each_other_where_the_columns_line_up() {
    let mut lined_up = 0;
    for (n, h) in harbours().iter().enumerate() {
        for from in h.cells() {
            for (key, back) in [(Dir::Down, Dir::Up), (Dir::Up, Dir::Down)] {
                let to = h.step(&from, key);
                if h.at(&to).0 == h.at(&from).0 {
                    lined_up += 1;
                    assert_eq!(h.step(&to, back), from, "{n}: {key:?} from {from:?}");
                }
            }
        }
    }
    assert!(lined_up > 1_000, "{lined_up}");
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
    let scene = Scene::new(1);
    for &filling in &fillings() {
        let h = harbour(&scene, filling);
        // Where the composer says such a ship stands: the last slot of its area.
        let mut layout = crate::world::layout::Layout::new();
        layout.set_view(scene.view());
        for area in [Area::Pier, Area::Anchorage, Area::Fishing] {
            let slot = layout.last_slot(area);
            let (x, y) = scene.view().to_screen(slot.x, slot.y);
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
fn the_first_four_ships_at_anchor_walk_as_a_square() {
    let h = harbour(&Scene::new(1), (0, 4, 0));
    let a = |i: usize| Some(format!("Anchorage{i}"));
    for (from, key, to) in [
        (0, Dir::Right, 2),
        (2, Dir::Right, 0),
        (2, Dir::Left, 0),
        (3, Dir::Right, 1),
        (0, Dir::Down, 3),
        (2, Dir::Down, 1),
        (1, Dir::Up, 2),
        (3, Dir::Up, 0),
    ] {
        assert_eq!(h.step(&a(from), key), a(to), "{key:?} from {from}");
    }
}

mod column;
