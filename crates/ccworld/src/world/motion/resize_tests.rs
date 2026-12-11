use super::tests::{T0, at, fleet, settled, step};
use super::*;
use crate::world::layout::{ANCHORAGE, FISHING, PIER};
use crate::world::route::SAIL_EDGE_LEFT;

/// A window other than 136 x 40.
fn wide() -> View {
    View::sized(204, 60)
}

/// A ship leaving `FISHING[0]` for the pier at `t_ms` = `T0 + 1_000`, and the motion with it
/// well under way.
fn voyage() -> (Motion, Vec<ShipDraw>) {
    let mut m = settled(&[at(1, FISHING[0])]);
    let berth = vec![at(1, PIER[1])];
    step(&mut m, berth.clone(), T0 + 1_000);
    let mid = step(&mut m, berth.clone(), T0 + 2_000);
    assert_eq!(m.underway(), 1);
    assert_ne!((mid[0].x, mid[0].y), (PIER[1].x, PIER[1].y));
    (m, berth)
}

#[test]
fn a_resize_mid_voyage_leaves_the_ship_at_its_slot_with_no_voyage() {
    let (mut m, berth) = voyage();
    m.resize(&wide());
    assert_eq!((m.len(), m.underway()), (1, 0));
    let d = step(&mut m, berth.clone(), T0 + 2_200);
    assert_eq!(d, berth);
    assert_eq!(m.underway(), 0);
}

#[test]
fn a_resize_to_the_same_view_changes_nothing() {
    let (mut m, berth) = voyage();
    m.resize(&View::new(1));
    assert_eq!(m.underway(), 1);
    m.resize(&View::sized(136, 40));
    assert_eq!(m.underway(), 1);
    assert_ne!(step(&mut m, berth, T0 + 2_200)[0].x, PIER[1].x);
    m.resize(&wide());
    m.resize(&wide());
    assert_eq!((m.len(), m.underway()), (1, 0));
}

#[test]
fn a_resize_moors_ships_that_wait_for_a_route_and_ships_still_sailing_in() {
    let first = fleet(&FISHING[..6]);
    let mut m = Motion::new();
    step(&mut m, first.clone(), 0);
    assert_eq!(m.underway(), ROUTES_PER_TICK, "the rest wait for a route");
    m.resize(&wide());
    assert_eq!((m.len(), m.underway()), (6, 0));
    let d = step(&mut m, first.clone(), 200);
    assert_eq!(d, first, "every ship lies at its slot");
    assert_eq!(m.underway(), 0);
}

#[test]
fn a_resize_drops_the_ghosts() {
    let ships = fleet(&[PIER[0], ANCHORAGE[3]]);
    let mut m = settled(&ships);
    let ghosts = m.advance(&mut ships[..1].to_vec(), T0 + 200);
    assert_eq!((ghosts.len(), m.ghosts()), (1, 1));
    m.resize(&wide());
    assert_eq!(m.ghosts(), 0);
    assert_eq!(m.advance(&mut ships[..1].to_vec(), T0 + 400), []);
    assert_eq!((m.len(), m.underway()), (1, 0));
}

#[test]
fn a_ship_that_comes_after_a_resize_sails_in_from_the_new_edge() {
    let mut m = settled(&fleet(&FISHING[..1]));
    let view = wide();
    m.resize(&view);
    let left = sail_edges(&view).0;
    assert_ne!(left, SAIL_EDGE_LEFT);
    let late = vec![at(0, FISHING[0]), at(1, PIER[0])];
    let d = step(&mut m, late, T0 + 200);
    assert_eq!((d[1].x, d[1].y), (left, PIER[0].y));
    assert_eq!(m.grid, Some(SeaGrid::for_view(&view)));
}

#[test]
fn a_ship_that_goes_after_a_resize_sails_off_past_the_new_edge() {
    let ships = fleet(&[PIER[0]]);
    let mut m = settled(&ships);
    m.resize(&wide());
    step(&mut m, ships.clone(), T0 + 200);
    m.advance(&mut Vec::new(), T0 + 400);
    let late = m.advance(&mut Vec::new(), T0 + 400 + VOYAGE_MAX_MS - 200);
    assert_eq!(late.len(), 1, "still sailing off");
    assert!(late[0].x < SAIL_EDGE_LEFT, "{}", late[0].x);
    assert_eq!(m.advance(&mut Vec::new(), T0 + 400 + VOYAGE_MAX_MS), []);
    assert_eq!(m.ghosts(), 0);
}

#[test]
fn after_a_settle_every_ship_lies_at_its_slot_new_ones_too_and_no_ghost_is_left() {
    let mut m = settled(&fleet(&[FISHING[0], PIER[0]]));
    m.settle();
    // Ship 0 changed slots, ship 1 went and ship 2 came while nobody looked.
    let now = vec![at(0, PIER[1]), at(2, ANCHORAGE[3])];
    let mut drawn = now.clone();
    assert_eq!(m.advance(&mut drawn, T0 + 60_000), []);
    assert_eq!(drawn, now);
    assert_eq!((m.len(), m.underway(), m.ghosts()), (2, 0, 0));
    // Once only: the next change sails.
    let next = vec![at(0, FISHING[1]), at(2, ANCHORAGE[3])];
    assert_ne!(step(&mut m, next.clone(), T0 + 60_200), next);
}
