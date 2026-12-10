//! The anchorage's spacing: how far apart the first n anchored ships lie at 136 x 40 and in
//! bigger windows, in which order they come, and that they keep to open water and clear of the
//! working ships. Must not know: how ships or their labels are drawn.

use super::super::{ANCHORAGE, ROWS, Slot, anchorage_slots, fishing_slots};
use crate::world::fixed::{Fx, fx, hypot};
use crate::world::geo::{CX, CY, View};
use crate::world::route::open_at;

/// The least distance between two of `slots`, in `Fx`.
fn least(slots: &[Slot]) -> Fx {
    let pairs = slots
        .iter()
        .enumerate()
        .flat_map(|(i, a)| slots[i + 1..].iter().map(move |b| (a, b)));
    pairs
        .map(|(a, b)| hypot(a.x - b.x, a.y - b.y))
        .min()
        .unwrap_or(Fx::MAX)
}

fn from_centre(s: &Slot) -> Fx {
    hypot(s.x - CX, s.y - CY)
}

/// The least distance between the first n anchorage slots at 136 x 40, in whole world units,
/// for n from 2 to 12. The order it replaced gave 161 for two and 41 from three on.
const LEAST: [i32; 11] = [244, 156, 156, 102, 86, 51, 43, 43, 43, 43, 43];

#[test]
fn the_first_n_anchored_ships_lie_as_far_apart_as_pinned() {
    for n in 2..=12 {
        assert_eq!(least(&ANCHORAGE[..n]) / 256, LEAST[n - 2], "{n} ships");
    }
}

#[test]
fn six_lie_three_north_and_three_south_evenly_across_the_island() {
    for (row, reach) in [(ROWS[0], 204), (ROWS[3], 172)] {
        let mut xs: Vec<Fx> = ANCHORAGE[..6]
            .iter()
            .filter(|s| s.y == fx(row))
            .map(|s| s.x)
            .collect();
        xs.sort_unstable();
        assert_eq!(xs.len(), 3, "row {row}");
        assert_eq!(
            xs[1], CX,
            "row {row}: the middle ship is at the island's middle"
        );
        assert_eq!(xs[1] - xs[0], xs[2] - xs[1], "row {row}: evenly");
        assert_eq!(xs[2] - xs[0], fx(reach), "row {row}: across");
    }
}

#[test]
fn up_to_six_no_two_ships_of_a_row_are_neighbours() {
    for (i, a) in ANCHORAGE[..6].iter().enumerate() {
        for b in &ANCHORAGE[i + 1..6] {
            if a.y == b.y {
                assert!((a.x - b.x).abs() >= fx(86), "{a:?} and {b:?}");
            }
        }
    }
}

#[test]
fn the_first_two_are_the_farthest_apart_of_all() {
    let first = hypot(
        ANCHORAGE[0].x - ANCHORAGE[1].x,
        ANCHORAGE[0].y - ANCHORAGE[1].y,
    );
    let farthest = ANCHORAGE
        .iter()
        .flat_map(|a| ANCHORAGE.iter().map(move |b| hypot(a.x - b.x, a.y - b.y)))
        .max();
    assert_eq!(Some(first), farthest);
}

#[test]
fn consecutive_anchored_ships_lie_north_and_south_and_the_corners_come_first() {
    for w in ANCHORAGE[..10].chunks(2) {
        assert_ne!(w[0].y < CY, w[1].y < CY, "{w:?}");
    }
    for w in [
        &ANCHORAGE[0..2],
        &ANCHORAGE[2..4],
        &ANCHORAGE[6..8],
        &ANCHORAGE[8..10],
    ] {
        assert_ne!(w[0].x < CX, w[1].x < CX, "{w:?}");
    }
    assert_eq!((ANCHORAGE[4].x, ANCHORAGE[5].x), (CX, CX));
    let outer = |s: &Slot| (s.x - CX).abs() >= fx(86);
    assert!(ANCHORAGE[..4].iter().all(outer));
    assert!(
        ANCHORAGE[4..]
            .iter()
            .all(|s| !outer(s) || s.y == fx(ROWS[2]))
    );
}

#[test]
fn the_last_two_lie_in_the_open_water_west_of_the_island() {
    for s in &ANCHORAGE[10..] {
        assert_eq!(s.y, fx(ROWS[2]), "{s:?}");
        assert!(s.x < CX, "{s:?}");
    }
    assert!(ANCHORAGE[..10].iter().all(|s| s.y != fx(ROWS[2])));
}

/// Every eighth width and sixth height from 136 x 40 to 420 x 130.
fn sizes() -> impl Iterator<Item = (u16, u16)> {
    (136..=420)
        .step_by(8)
        .flat_map(|c| (40..=130).step_by(6).map(move |r| (c, r)))
}

#[test]
fn in_every_window_the_anchorage_is_open_water_and_no_closer_together() {
    for (cols, rows) in sizes() {
        let view = View::sized(cols, rows);
        let slots = anchorage_slots(&view);
        for s in &slots {
            assert!(open_at(&view, s.x, s.y), "{cols}x{rows} {s:?}");
        }
        for n in 2..=12 {
            assert!(
                least(&slots[..n]) >= least(&ANCHORAGE[..n]),
                "{cols}x{rows}: {n} ships"
            );
        }
    }
}

/// In a tall window the north and south rows of both areas move out a long way, so the
/// comparison is made row by row: an anchored ship lies nearer the island than every working
/// ship of its own row, and a band of open water from every working ship.
#[test]
fn in_every_window_anchored_ships_stay_clearly_nearer_the_island_than_working_ones() {
    for (cols, rows) in sizes() {
        let view = View::sized(cols, rows);
        let (anchored, working) = (anchorage_slots(&view), fishing_slots(&view));
        for a in &anchored {
            for f in &working {
                assert!(
                    hypot(a.x - f.x, a.y - f.y) >= fx(64),
                    "{cols}x{rows} {a:?} {f:?}"
                );
                if f.row == a.row {
                    assert!(
                        from_centre(a) + fx(32) <= from_centre(f),
                        "{cols}x{rows} {a:?} {f:?}"
                    );
                }
            }
        }
    }
}

/// The anchorage at 272 x 80 in whole world units, in number order.
const PINNED_272: [(i32, i32); 12] = [
    (303, -20),
    (-5, 212),
    (-31, -20),
    (277, 212),
    (136, -20),
    (136, 212),
    (52, -20),
    (206, 212),
    (219, -20),
    (65, 212),
    (-44, 119),
    (30, 119),
];

#[test]
fn a_272_by_80_window_spreads_the_anchorage_into_its_extra_water() {
    let got = anchorage_slots(&View::sized(272, 80)).map(|s| (s.x / 256, s.y / 256));
    assert_eq!(got, PINNED_272);
    for (s, base) in anchorage_slots(&View::sized(272, 80))
        .iter()
        .zip(&ANCHORAGE)
    {
        assert_eq!(
            (s.mirror, s.label_above, s.row),
            (base.mirror, base.label_above, base.row)
        );
    }
}
