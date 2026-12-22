//! The fishing slots and the islands of the open water: a view shows no island in a slot's
//! way, measured to the coast as it is drawn, and every slot is reached without crossing land.

use std::collections::BTreeMap;

use super::{FISHING, Slot, fishing_slots};
use crate::world::fixed::{Fx, floor, fx, hypot};
use crate::world::geo::isles::{Isle, Lookup, Shown, around};
use crate::world::geo::{View, land_in, land_with};
use crate::world::route::{SeaGrid, sail_edges};
use crate::world::ship::{Rig, hull_len};

/// The points of the coast of `isle`: land with water beside it, a unit apart.
fn coast(isle: &Isle) -> Vec<(Fx, Fx)> {
    let mut all = Lookup::new(Shown::ALL);
    let mut land = |x, y| land_with(&mut all, x, y);
    let b = isle.reach;
    let mut points = Vec::new();
    for x in floor(b.cx - b.rx) - 1..=floor(b.cx + b.rx) + 1 {
        for y in floor(b.cy - b.ry) - 1..=floor(b.cy + b.ry) + 1 {
            let (x, y) = (fx(x), fx(y));
            let beside = [(fx(1), 0), (-fx(1), 0), (0, fx(1)), (0, -fx(1))];
            if land(x, y).is_some() && beside.iter().any(|d| land(x + d.0, y + d.1).is_none()) {
                points.push((x, y));
            }
        }
    }
    points
}

/// Every size the other sweeps of the fishing slots cover, at every third width.
fn sweep() -> Vec<(u16, u16)> {
    let mut sizes: Vec<(u16, u16)> = (136..=420)
        .step_by(3)
        .flat_map(|c| (40..=130).step_by(4).map(move |r| (c, r)))
        .collect();
    sizes.extend((163..=197).flat_map(|c| (45..=49).map(move |r| (c, r))));
    sizes.extend([
        (540, 160),
        (600, 200),
        (680, 200),
        (1000, 300),
        (4000, 1000),
    ]);
    sizes
}

#[test]
fn no_shown_island_crowds_a_fishing_slot_at_any_size() {
    let mut coasts: BTreeMap<(Fx, Fx), Vec<(Fx, Fx)>> = BTreeMap::new();
    let half = hull_len(Rig::Ship) / 2;
    let mut near = Vec::new();
    let mut beside = 0;
    for (cols, rows) in sweep() {
        let view = View::sized(cols, rows);
        for (number, slot) in fishing_slots(&view).iter().enumerate() {
            let lo = (slot.x - half - fx(90), slot.y - fx(90));
            let hi = (slot.x + half + fx(90), slot.y + fx(90));
            for isle in around(Shown::of(&view), lo, hi) {
                let points = coasts
                    .entry((isle.reach.cx, isle.reach.cy))
                    .or_insert_with(|| coast(&isle));
                for &(x, y) in points.iter() {
                    let along = x.clamp(slot.x - half, slot.x + half);
                    let (across, down) = ((x - slot.x).abs(), y - slot.y);
                    // Fifty units from the hull, and clear of where a full crew's dories and
                    // the ship's label lie.
                    let crowds = hypot(x - along, down) < fx(50)
                        || (across < fx(80) && down > -fx(26) && down < fx(36));
                    if crowds {
                        near.push((cols, rows, number));
                    }
                    beside += u32::from(across < fx(120) && down.abs() < fx(90));
                }
            }
            assert_eq!(land_in(&view, slot.x, slot.y), None);
        }
    }
    assert!(near.is_empty(), "{}: {:?}", near.len(), near.first());
    assert!(beside > 0, "no slot came near an island");
}

#[test]
fn every_fishing_slot_is_reached_from_both_edges_without_crossing_land() {
    for (cols, rows) in [(204, 60), (272, 80), (408, 120), (680, 200)] {
        let view = View::sized(cols, rows);
        let (left, right) = sail_edges(&view);
        let grid = SeaGrid::for_view(&view);
        for Slot { x, y, .. } in fishing_slots(&view) {
            for edge in [left, right] {
                let route = grid.route((edge, y), (x, y));
                assert!(!route.fallback(), "{cols}x{rows} {} {}", x / 256, y / 256);
                for w in route.points().windows(2) {
                    let (a, b) = (w[0], w[1]);
                    for i in 0..=64 {
                        let at = (a.0 + (b.0 - a.0) * i / 64, a.1 + (b.1 - a.1) * i / 64);
                        let dry = land_in(&view, at.0, at.1);
                        assert_eq!(dry, None, "{cols}x{rows} {} {}", at.0 / 256, at.1 / 256);
                    }
                }
            }
        }
    }
}

#[test]
fn the_smallest_window_keeps_its_slots() {
    assert_eq!(fishing_slots(&View::new(1)), FISHING);
}
