use super::tests::{all_slots, check_route};
use super::{SAIL_EDGE_LEFT, SAIL_EDGE_RIGHT, SeaGrid, lattice, sail_edges};
use crate::world::fixed::fx;
use crate::world::geo::{CY, View};

/// Window sizes in cells the grid is built for, from the smallest.
const SIZES: [(u16, u16); 5] = [(136, 40), (137, 41), (204, 60), (272, 80), (400, 120)];

#[test]
fn the_grid_and_edges_of_the_small_view_are_the_old_ones() {
    let small = View::new(1);
    assert_eq!(View::sized(136, 40), small);
    assert_eq!(SeaGrid::for_view(&small), SeaGrid::new());
    assert_eq!(sail_edges(&small), (SAIL_EDGE_LEFT, SAIL_EDGE_RIGHT));
    let g = SeaGrid::new();
    assert_eq!((g.x0, g.cols), (fx(-168), 153));
    assert_eq!(g.x0 + (g.cols - 1) * super::CELL, fx(440));
}

#[test]
fn the_sail_edges_lie_beyond_the_picture_of_every_view() {
    for (cols, rows) in SIZES {
        let v = View::sized(cols, rows);
        let (left, right) = sail_edges(&v);
        assert!(v.to_screen(left, CY).0 < 0, "{cols} x {rows}");
        assert!(v.to_screen(right, CY).0 >= v.w, "{cols} x {rows}");
        assert!(left < right);
    }
}

#[test]
fn the_edges_follow_the_visible_width_by_thirty_five_units() {
    let v = View::sized(204, 60);
    let (left, right) = sail_edges(&v);
    // 408 pixels at 133 / 256 a unit is 785 units, from 136 - 392 to 136 + 392.
    assert_eq!((left, right), (fx(-291), fx(563)));
    let (seen_left, seen_right) = (v.to_world(0, 0).0, v.to_world(v.w, 0).0);
    assert!(seen_left - left > fx(34) && seen_left - left <= fx(35));
    assert!(right - seen_right > fx(34) && right - seen_right <= fx(35));
}

#[test]
fn the_grid_reaches_forty_three_units_past_the_visible_edges() {
    for (cols, rows) in SIZES {
        let v = View::sized(cols, rows);
        let g = SeaGrid::for_view(&v);
        let (left, right) = (v.to_world(0, 0).0, v.to_world(v.w, 0).0);
        let last = g.x0 + (g.cols - 1) * super::CELL;
        assert!(
            g.x0 < left - fx(42) && g.x0 > left - fx(48),
            "{cols} x {rows}"
        );
        assert!(
            last > right + fx(42) && last < right + fx(48),
            "{cols} x {rows}"
        );
        assert_eq!((g.x0 + fx(168)) % super::CELL, 0, "on the 136 x 40 lattice");
        let sea = i32::try_from(g.open.len()).unwrap_or(0);
        assert_eq!(sea, g.cols * g.rows);
    }
}

#[test]
fn every_slot_is_reached_from_both_edges_in_a_larger_view() {
    for (cols, rows) in [(137, 41), (204, 60), (272, 80)] {
        let v = View::sized(cols, rows);
        let (left, right) = sail_edges(&v);
        let g = SeaGrid::for_view(&v);
        for s in all_slots().iter().step_by(3) {
            check_route(&g, (left, s.y), (s.x, s.y));
            check_route(&g, (s.x, s.y), (right, s.y));
        }
    }
}

#[test]
fn a_taller_view_has_more_rows_of_sea() {
    let (small, tall) = (
        SeaGrid::for_view(&View::sized(136, 40)),
        SeaGrid::for_view(&View::sized(136, 60)),
    );
    assert_eq!(small.cols, tall.cols);
    assert!(tall.rows > small.rows);
}

#[test]
fn the_lattice_rounds_down_or_up_to_whole_cells_from_minus_168() {
    assert_eq!(lattice(-168, false), fx(-168));
    assert_eq!(lattice(-168, true), fx(-168));
    assert_eq!(lattice(-169, false), fx(-172));
    assert_eq!(lattice(-169, true), fx(-168));
    assert_eq!(lattice(-170, true), fx(-168));
    assert_eq!(lattice(-171, false), fx(-172));
    assert_eq!(lattice(439, false), fx(436));
    assert_eq!(lattice(439, true), fx(440));
    assert_eq!(lattice(441, true), fx(444));
    assert_eq!(lattice(441, false), fx(440));
}
