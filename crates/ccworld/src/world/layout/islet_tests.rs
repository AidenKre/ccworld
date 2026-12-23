//! The water between a fishing ship and the islets (issue #463), measured to the coast as it is
//! drawn, wobble and all, and not to the ellipse an islet is made from.

use super::{FISHING, Slot, fishing_slots};
use crate::world::fixed::{Fx, fx, hypot};
use crate::world::geo::{View, land};
use crate::world::ship::{Rig, hull_len};

/// The spacing of the points the coast is found at.
const STEP: Fx = 128;

/// The points of every islet's coast: land with water beside it.
fn coast() -> Vec<(Fx, Fx)> {
    let dry = |x: Fx, y: Fx| land(x, y).is_some_and(|who| who > 0);
    let mut points = Vec::new();
    for i in (-160 * 2)..(440 * 2) {
        for j in 0..(240 * 2) {
            let (x, y) = (i * STEP, j * STEP);
            let edge = [(STEP, 0), (-STEP, 0), (0, STEP), (0, -STEP)];
            if dry(x, y) && edge.iter().any(|&(dx, dy)| !dry(x + dx, y + dy)) {
                points.push((x, y));
            }
        }
    }
    points
}

/// The open water between the hull of the largest rig at `slot` and the nearest islet, or
/// `most` if there is at least that much.
fn water(coast: &[(Fx, Fx)], slot: &Slot, most: Fx) -> Fx {
    let half = hull_len(Rig::Ship) / 2;
    coast
        .iter()
        .filter(|p| (p.0 - slot.x).abs() < half + most && (p.1 - slot.y).abs() < most)
        .map(|p| {
            let along = p.0.clamp(slot.x - half, slot.x + half);
            hypot(p.0 - along, p.1 - slot.y)
        })
        .fold(most, Fx::min)
}

/// Every size the other sweeps of the fishing slots cover.
fn sweep() -> Vec<(u16, u16)> {
    let mut sizes: Vec<(u16, u16)> = (136..=420)
        .flat_map(|c| (40..=130).step_by(4).map(move |r| (c, r)))
        .collect();
    sizes.extend((163..=197).flat_map(|c| (45..=49).map(move |r| (c, r))));
    sizes.extend([
        (136, 44),
        (136, 50),
        (150, 50),
        (160, 45),
        (170, 48),
        (200, 50),
    ]);
    sizes.extend([(204, 50), (155, 60), (150, 100)]);
    sizes.extend([(600, 200), (1000, 300), (4000, 1000)]);
    sizes
}

#[test]
fn the_outer_south_ships_lie_clear_of_the_islets_below_them_at_136_by_40() {
    let coast = coast();
    let slots = fishing_slots(&View::sized(136, 40));
    for (number, x) in [(6, -86), (7, 358)] {
        let slot = &slots[number];
        assert_eq!(slot.x, fx(x));
        let got = water(&coast, slot, fx(40));
        assert!(got >= fx(20), "slot {number}: {} units", got / 256);
    }
}

#[test]
fn every_fishing_slot_has_twenty_units_of_water_to_every_islet_at_every_size() {
    let coast = coast();
    let mut near = Vec::new();
    for (cols, rows) in sweep() {
        for (number, slot) in fishing_slots(&View::sized(cols, rows)).iter().enumerate() {
            let got = water(&coast, slot, fx(20));
            if got < fx(20) {
                near.push((got, cols, rows, number));
            }
        }
    }
    near.sort_unstable();
    assert!(
        near.is_empty(),
        "{} slots too near, the least water {:?} (1/256 units, cols, rows, number)",
        near.len(),
        near.first()
    );
}

/// The least distance between two slots at 136 x 40 is that of the north row and the middle one.
#[test]
fn no_two_fishing_slots_lie_closer_than_two_rows_at_any_size() {
    for (cols, rows) in sweep() {
        let slots = fishing_slots(&View::sized(cols, rows));
        for (i, a) in slots.iter().enumerate() {
            for b in &slots[i + 1..] {
                let apart = hypot(a.x - b.x, a.y - b.y);
                assert!(apart >= fx(48), "{cols}x{rows}: {} units", apart / 256);
            }
        }
    }
    assert_eq!(FISHING.len(), 12);
}
