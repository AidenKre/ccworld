//! Tests that the voyages between the harbour's slots step a ship as far in every window size
//! and zoom: the five-second cap fixes a step by the route's length, which the window leaves
//! alone.

use super::*;
use crate::world::layout::{CALM, FISHING, PIER, Slot};

/// The most pixels, over the slots' routes in both directions, that a ship moves in either
/// direction in one frame of `view`, per pixel of its zoom.
fn longest_step(view: &View) -> i32 {
    let grid = SeaGrid::for_view(view);
    let slots: Vec<Slot> = [&CALM[..], &PIER, &FISHING[6..8]].concat();
    let mut most = 0;
    for from in &slots {
        for to in &slots {
            let route = grid.route((from.x, from.y), (to.x, to.y));
            let ms = duration_ms(route.len_units());
            let frames = ms / 200;
            let path: Vec<(i32, i32)> = (0..=frames)
                .map(|f| {
                    let p = route.at(u32::try_from(f * 1000 / frames.max(1)).unwrap_or(1000));
                    view.to_screen(p.x, p.y)
                })
                .collect();
            for w in path.windows(2) {
                let st = (w[1].0 - w[0].0).abs().max((w[1].1 - w[0].1).abs());
                most = most.max(st);
            }
        }
    }
    most / view.k
}

#[test]
fn a_voyage_steps_as_far_in_every_window_size_and_no_further_at_double_zoom() {
    let small = longest_step(&View::new(1));
    assert!(small > 0);
    // The routes are planned on one lattice in world units, so a bigger window shows more sea
    // round the island and leaves the voyages between the slots as they are.
    assert_eq!(longest_step(&View::sized(204, 60)), small);
    assert_eq!(longest_step(&View::sized(272, 80)), small);
    assert!(longest_step(&View::new(2)) <= small);
}

#[test]
fn a_voyage_is_told_in_thousandths_from_the_wait_for_a_route_to_the_mooring() {
    let ship = |slot: Slot| ShipDraw {
        look: crate::world::ship::ShipLook {
            rig: crate::world::ship::Rig::Brig,
            sails: crate::world::ship::Sails::Set,
            ports_lit: 0,
            ports_red: false,
            flag: None,
            masthead: None,
            seed: 1,
        },
        x: slot.x,
        y: slot.y,
        mirror: slot.mirror,
        wake: false,
        cable: false,
        phase: 0,
        key: 7,
        fx: ShipFx::default(),
    };
    let mut m = Motion::new();
    m.settle();
    m.advance(&mut [ship(FISHING[0])], 0);
    assert_eq!(m.voyage(7, 0), None, "moored");
    assert_eq!(m.voyage(8, 0), None, "never seen");
    m.advance(&mut [ship(PIER[1])], 1_000);
    let route = SeaGrid::new().route((FISHING[0].x, FISHING[0].y), (PIER[1].x, PIER[1].y));
    let ms = duration_ms(route.len_units());
    assert_eq!(m.voyage(7, 1_000), Some(0));
    assert!(m.is_sailing(7) && !m.is_sailing(8));
    let quarter = i32::try_from(ms / 4 * 1000 / ms).unwrap();
    assert_eq!(m.voyage(7, 1_000 + ms / 4), Some(quarter));
    assert!((249..=250).contains(&quarter));
    assert_eq!(m.voyage(7, 1_000 + ms * 2), Some(1_000));
    // More ships than routes in one call: the last waits where it is.
    let mut all: Vec<ShipDraw> = (0..=ROUTES_PER_TICK as u64)
        .map(|i| ShipDraw {
            key: 20 + i,
            ..ship(PIER[1])
        })
        .collect();
    m.advance(&mut all, 2_000);
    assert_eq!(m.voyage(20 + ROUTES_PER_TICK as u64, 2_400), Some(0));
    assert!(!m.is_sailing(20 + ROUTES_PER_TICK as u64), "it waits");
}
