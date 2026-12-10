//! The anchorage's order: a few ships at anchor lie well apart, and a ship lies beside another
//! only when every free slot would. Must not know: the moving rule, beyond what `place` returns.

use super::super::{ANCHORAGE, Area, Layout, Slot};
use crate::world::fixed::{Fx, fx};
use crate::world::geo::CX;

/// The longest hull, in world units.
const HULL: i32 = 34;

/// Where `n` ships at anchor lie, placed by the layout from empty.
fn anchored(n: usize) -> Vec<Slot> {
    let ids: Vec<String> = (0..n).map(|i| format!("ship-{i}")).collect();
    let ships: Vec<(&str, Option<Area>)> = ids
        .iter()
        .map(|id| (id.as_str(), Some(Area::Anchorage)))
        .collect();
    Layout::new().place(&ships).into_iter().flatten().collect()
}

/// Whether `a` and `b` lie in one row with no anchorage slot between them.
fn side_by_side(a: &Slot, b: &Slot) -> bool {
    let (lo, hi) = (a.x.min(b.x), a.x.max(b.x));
    a.y == b.y && lo != hi && !ANCHORAGE.iter().any(|s| s.y == a.y && lo < s.x && s.x < hi)
}

/// How many pairs of `ships` lie side by side.
fn pairs_side_by_side(ships: &[Slot]) -> usize {
    ships
        .iter()
        .enumerate()
        .map(|(i, a)| ships[i + 1..].iter().filter(|b| side_by_side(a, b)).count())
        .sum()
}

/// The narrowest gap between two slots of one row: a slot's width.
fn slot_width() -> Fx {
    ANCHORAGE
        .iter()
        .flat_map(|a| ANCHORAGE.iter().map(move |b| (a, b)))
        .filter(|(a, b)| a.y == b.y && a.x != b.x)
        .map(|(a, b)| (a.x - b.x).abs())
        .min()
        .unwrap_or(0)
}

#[test]
fn up_to_four_ships_at_anchor_have_a_slot_of_water_between_hulls_of_one_row() {
    let width = slot_width();
    assert!(width >= fx(40), "{width}");
    for n in 1..=4 {
        let ships = anchored(n);
        assert_eq!(ships.len(), n);
        for (i, a) in ships.iter().enumerate() {
            for b in ships[i + 1..].iter().filter(|b| b.y == a.y) {
                assert!(!side_by_side(a, b), "{n}: {a:?} {b:?}");
                let water = (a.x - b.x).abs() - fx(HULL);
                assert!(water >= width, "{n}: {a:?} {b:?} {water}");
            }
        }
    }
}

#[test]
fn the_pairs_side_by_side_for_one_to_twelve_ships_at_anchor() {
    let got: Vec<usize> = (1..=12).map(|n| pairs_side_by_side(&anchored(n))).collect();
    assert_eq!(got, [0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 8, 10]);
}

#[test]
fn a_ship_lies_beside_another_only_when_every_free_slot_would() {
    for n in 1..=12 {
        let ships = anchored(n);
        let (before, new) = ships.split_at(n - 1);
        let crowded = |s: &Slot| before.iter().any(|b| side_by_side(s, b));
        if crowded(&new[0]) {
            let free = ANCHORAGE.iter().filter(|s| !before.contains(s));
            assert!(free.clone().all(crowded), "{n}: {new:?}");
        }
    }
}

#[test]
fn each_quarter_takes_its_second_slot_out_then_its_outer_then_its_inner() {
    for (k, s) in ANCHORAGE.iter().enumerate() {
        let mut quarter: Vec<Fx> = ANCHORAGE
            .iter()
            .filter(|t| t.y == s.y && (t.x < CX) == (s.x < CX))
            .map(|t| (t.x - CX).abs())
            .collect();
        quarter.sort_unstable();
        assert_eq!(quarter.len(), 3, "{s:?}");
        let out = quarter.iter().position(|&d| d == (s.x - CX).abs());
        assert_eq!(out, Some([1, 2, 0][k / 4]), "number {k}: {s:?}");
    }
}

#[test]
fn the_first_four_lie_as_far_either_side_of_the_middle() {
    let west: Vec<Fx> = ANCHORAGE[..4]
        .iter()
        .filter(|s| s.x < CX)
        .map(|s| CX - s.x)
        .collect();
    let east: Vec<Fx> = ANCHORAGE[..4]
        .iter()
        .filter(|s| s.x > CX)
        .map(|s| s.x - CX)
        .collect();
    assert_eq!(west.len(), 2);
    assert_eq!(east.len(), 2);
    assert!(
        west.iter()
            .chain(&east)
            .all(|&d| (d - west[0]).abs() <= fx(1))
    );
}
