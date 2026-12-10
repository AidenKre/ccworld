use super::*;
use crate::world::effects::ShipFx;
use crate::world::fixed::fx;
use crate::world::layout::{ANCHORAGE, FISHING, PIER, Slot};
use crate::world::route::{SAIL_EDGE_LEFT, SAIL_EDGE_RIGHT};
use crate::world::ship::{FLAG_BLOCKED, Rig, Sails, ShipLook};

pub(super) fn look(flag: Option<ccworld_term::Rgb>) -> ShipLook {
    ShipLook {
        rig: Rig::Ship,
        sails: Sails::Set,
        ports_lit: 0,
        ports_red: false,
        flag,
        masthead: None,
        seed: 7,
    }
}

/// A ship at `slot` as `ship_draws` gives it: no wake, at anchor.
pub(super) fn at(key: u64, slot: Slot) -> ShipDraw {
    ShipDraw {
        look: look(None),
        x: slot.x,
        y: slot.y,
        mirror: slot.mirror,
        wake: false,
        cable: true,
        phase: 0,
        key,
        fx: ShipFx::default(),
    }
}

/// Ships 0, 1, 2 and so on at `slots`.
pub(super) fn fleet(slots: &[Slot]) -> Vec<ShipDraw> {
    (0..).zip(slots).map(|(key, &s)| at(key, s)).collect()
}

/// Where and which way a drawn ship lies.
fn pose(d: &ShipDraw) -> (Fx, Fx, bool) {
    (d.x, d.y, d.mirror)
}

/// `draws` advanced at `t_ms`, returned.
pub(super) fn step(m: &mut Motion, mut draws: Vec<ShipDraw>, t_ms: u64) -> Vec<ShipDraw> {
    m.advance(&mut draws, t_ms);
    draws
}

/// When the ships given to `settled` all lie in their slots.
pub(super) const T0: u64 = 6_000;

/// A motion that has drawn `draws` every 200 ms from 0 to `T0`: long enough for twelve
/// ships to sail in and moor.
pub(super) fn settled(draws: &[ShipDraw]) -> Motion {
    let mut m = Motion::new();
    for t in (0..=T0).step_by(200) {
        step(&mut m, draws.to_vec(), t);
    }
    assert_eq!((m.underway(), m.ghosts()), (0, 0));
    m
}

#[test]
fn a_voyage_takes_its_length_at_thirty_units_a_second_within_two_to_five_seconds() {
    assert_eq!(
        (SPEED_UNITS_PER_S, VOYAGE_MIN_MS, VOYAGE_MAX_MS),
        (30, 2_000, 5_000)
    );
    assert_eq!(duration_ms(30), 2_000);
    assert_eq!(duration_ms(59), 2_000);
    assert_eq!(duration_ms(60), 2_000);
    assert_eq!(duration_ms(61), 2_033);
    assert_eq!(duration_ms(90), 3_000);
    assert_eq!(duration_ms(149), 4_966);
    assert_eq!(duration_ms(150), 5_000);
    assert_eq!(duration_ms(151), 5_000);
    assert_eq!(duration_ms(400), 5_000);
    assert_eq!(duration_ms(0), 2_000);
    assert_eq!(duration_ms(-5), 2_000);
}

#[test]
fn a_settled_ship_stays_untouched() {
    assert!(Motion::new().is_empty());
    let first = vec![at(1, FISHING[11]), at(2, PIER[7])];
    let mut m = settled(&first);
    assert_eq!(step(&mut m, first.clone(), T0 + 200), first);
    assert_eq!(step(&mut m, first.clone(), T0 + 400), first);
    assert_eq!((m.len(), m.underway()), (2, 0));
    assert!(!m.is_empty());
}

#[test]
fn a_ship_sails_from_its_old_slot_to_its_new_berth_along_the_route() {
    let mut m = settled(&[at(1, FISHING[0])]);
    let mut berth = at(1, PIER[1]);
    berth.look = look(Some(FLAG_BLOCKED));
    let route = SeaGrid::new().route((FISHING[0].x, FISHING[0].y), (PIER[1].x, PIER[1].y));
    let dur = duration_ms(route.len_units());
    assert!(dur > 2_000 && dur < 5_000, "{dur}");
    let first = step(&mut m, vec![berth.clone()], T0 + 1_000);
    assert_eq!(
        first[0].look, berth.look,
        "the new look from the first frame"
    );
    assert_eq!((first[0].x, first[0].y), (FISHING[0].x, FISHING[0].y));
    for t in (0..dur).step_by(200) {
        let d = step(&mut m, vec![berth.clone()], T0 + 1_000 + t);
        let p = route.at(u32::try_from(t * 1000 / dur).unwrap_or(0));
        assert_eq!(pose(&d[0]), (p.x, p.y, p.heading_left), "t {t}");
        assert!(d[0].wake && d[0].fx.underway && !d[0].cable, "t {t}");
        assert_eq!(d[0].look, berth.look);
        assert_eq!(m.underway(), 1);
    }
    let last = step(&mut m, vec![berth.clone()], T0 + 1_000 + dur - 200);
    assert_ne!(pose(&last[0]), pose(&berth), "still sailing 200 ms short");
    for t in [dur, dur + 200, dur + 60_000] {
        let d = step(&mut m, vec![berth.clone()], T0 + 1_000 + t);
        assert_eq!(d, vec![berth.clone()], "t {t}");
        assert_eq!(m.underway(), 0);
    }
}

#[test]
fn a_ship_underway_faces_the_way_it_sails() {
    let mut m = settled(&[at(1, FISHING[8])]);
    let route = SeaGrid::new().route((FISHING[8].x, FISHING[8].y), (PIER[5].x, PIER[5].y));
    let dur = duration_ms(route.len_units());
    let mut facings = Vec::new();
    for t in (0..dur).step_by(200) {
        let d = step(&mut m, vec![at(1, PIER[5])], T0 + t);
        let p = route.at(u32::try_from(t * 1000 / dur).unwrap_or(0));
        assert_eq!(d[0].mirror, p.heading_left, "t {t}");
        facings.push(d[0].mirror);
    }
    assert!(facings.contains(&true), "sails west from the east grounds");
    assert!(!PIER[5].mirror && FISHING[8].mirror);
}

#[test]
fn a_retarget_halfway_starts_the_new_route_where_the_ship_is() {
    let mut m = settled(&[at(1, FISHING[11])]);
    step(&mut m, vec![at(1, PIER[1])], T0);
    let mut other = settled(&[at(1, FISHING[11])]);
    step(&mut other, vec![at(1, PIER[1])], T0);
    let before = step(&mut other, vec![at(1, PIER[1])], T0 + 1_200);
    let after = step(&mut m, vec![at(1, ANCHORAGE[6])], T0 + 1_200);
    assert_eq!((after[0].x, after[0].y), (before[0].x, before[0].y));
    assert_ne!((after[0].x, after[0].y), (FISHING[11].x, FISHING[11].y));
    let route = SeaGrid::new().route((before[0].x, before[0].y), (ANCHORAGE[6].x, ANCHORAGE[6].y));
    assert_eq!(
        after[0].mirror,
        route.at(0).heading_left,
        "turns to its new course"
    );
    let dur = duration_ms(route.len_units());
    let d = step(&mut m, vec![at(1, ANCHORAGE[6])], T0 + 1_200 + dur / 2);
    let p = route.at(u32::try_from((dur / 2) * 1000 / dur).unwrap_or(0));
    assert_eq!(pose(&d[0]), (p.x, p.y, p.heading_left));
    let end = step(&mut m, vec![at(1, ANCHORAGE[6])], T0 + 1_200 + dur);
    assert_eq!(end, vec![at(1, ANCHORAGE[6])]);
}

#[test]
fn a_retarget_after_arriving_starts_from_the_berth_it_reached() {
    let mut m = settled(&[at(1, FISHING[11])]);
    step(&mut m, vec![at(1, PIER[1])], T0);
    // The voyage ends by 5 s; this call is the first to see it, and the ship turns at once.
    let d = step(&mut m, vec![at(1, ANCHORAGE[6])], T0 + 9_000);
    let route = SeaGrid::new().route((PIER[1].x, PIER[1].y), (ANCHORAGE[6].x, ANCHORAGE[6].y));
    let head = route.at(0);
    assert_eq!(pose(&d[0]), (PIER[1].x, PIER[1].y, head.heading_left));
    assert_eq!((head.x, head.y), (PIER[1].x, PIER[1].y));
    assert_eq!(m.underway(), 1);
}

#[test]
fn at_most_three_routes_are_planned_a_call_and_waiting_ships_stay_put() {
    let from: Vec<ShipDraw> = fleet(&FISHING[..7]);
    let mut m = settled(&from);
    let to: Vec<ShipDraw> = fleet(&ANCHORAGE[..7]);
    let mut sailing = Vec::new();
    for (call, want) in [(1_u64, 3), (2, 6), (3, 7)] {
        let d = step(&mut m, to.clone(), T0 + call * 200);
        assert_eq!(m.underway(), want, "call {call}");
        let moving: Vec<u64> = d.iter().filter(|s| s.fx.underway).map(|s| s.key).collect();
        assert_eq!(moving.len(), want, "call {call}");
        assert!(
            moving.starts_with(&sailing),
            "the earlier ones keep sailing"
        );
        for s in d.iter().filter(|s| !s.fx.underway) {
            assert_eq!(
                pose(s),
                pose(&at(s.key, FISHING[usize::try_from(s.key).unwrap_or(0)])),
                "{} waits",
                s.key
            );
            assert!(!s.wake);
        }
        sailing = moving;
    }
    assert_eq!(ROUTES_PER_TICK, 3);
}

#[test]
fn the_oldest_change_is_planned_first() {
    let from: Vec<ShipDraw> = fleet(&FISHING[..7]);
    let mut m = settled(&from);
    let mut d = from.clone();
    d[3..].clone_from_slice(&fleet(&ANCHORAGE[..7])[3..]);
    step(&mut m, d.clone(), T0 + 200);
    d[..3].clone_from_slice(&fleet(&ANCHORAGE[..3]));
    // Ship 6 has waited since 200; ships 0 to 2 changed at 400, so 6 goes before 2.
    let later = step(&mut m, d, T0 + 400);
    let moving: Vec<u64> = later
        .iter()
        .filter(|s| s.fx.underway)
        .map(|s| s.key)
        .collect();
    assert_eq!(moving, [0, 1, 3, 4, 5, 6]);
    assert_eq!(pose(&later[2]), pose(&from[2]));
}

#[test]
fn a_ghost_that_reaches_the_edge_is_forgotten_and_the_same_inputs_give_the_same_poses() {
    let mut a = settled(&[at(1, FISHING[11]), at(2, FISHING[6])]);
    let mut b = settled(&[at(1, FISHING[11]), at(2, FISHING[6])]);
    assert_eq!(a.len(), 2);
    for t in (200..3_000).step_by(200) {
        let da = step(&mut a, vec![at(1, PIER[5]), at(2, ANCHORAGE[10])], T0 + t);
        let db = step(&mut b, vec![at(1, PIER[5]), at(2, ANCHORAGE[10])], T0 + t);
        assert_eq!(da, db, "t {t}");
    }
    step(&mut a, vec![at(2, ANCHORAGE[10])], T0 + 3_000);
    assert_eq!((a.len(), a.underway(), a.ghosts()), (1, 1, 1));
    for t in (3_200..9_000).step_by(200) {
        step(&mut a, vec![at(2, ANCHORAGE[10])], T0 + t);
    }
    assert_eq!((a.len(), a.ghosts()), (1, 0));
    // Back after being forgotten, it is new again: it sails in from the nearer edge.
    let back = step(
        &mut a,
        vec![at(1, PIER[5]), at(2, ANCHORAGE[10])],
        T0 + 9_000,
    );
    assert_eq!((back[0].x, back[0].y), (SAIL_EDGE_LEFT, PIER[5].y));
    step(&mut a, Vec::new(), T0 + 9_200);
    assert!(a.is_empty());
    assert_eq!(a.ghosts(), 2);
}

#[test]
fn the_grid_is_built_with_the_first_frame_not_the_first_voyage() {
    let mut m = Motion::default();
    assert!(m.grid.is_none(), "nothing built before the scene starts");
    step(&mut m, Vec::new(), 0);
    assert_eq!(m.grid, Some(SeaGrid::new()));
}

#[test]
fn a_waiting_ship_whose_slot_flips_back_is_moored_not_underway() {
    let mut m = settled(&fleet(&FISHING[..4]));
    step(&mut m, fleet(&ANCHORAGE[..4]), T0 + 200);
    assert_eq!(m.underway(), 3, "the fourth waits for a route");
    let mut back = fleet(&ANCHORAGE[..3]);
    back.push(at(3, FISHING[3]));
    let d = step(&mut m, back, T0 + 400);
    assert_eq!(m.underway(), 3);
    assert_eq!(pose(&d[3]), pose(&at(3, FISHING[3])));
    assert!(!d[3].fx.underway && !d[3].wake && d[3].cable);
}

#[test]
fn a_changed_facing_at_the_same_place_shows_at_once_without_a_voyage() {
    let mut m = settled(&fleet(&FISHING[..1]));
    let mut flipped = at(0, FISHING[0]);
    flipped.mirror = !flipped.mirror;
    let d = step(&mut m, vec![flipped.clone()], T0 + 200);
    assert_eq!(pose(&d[0]), pose(&flipped));
    assert_eq!(m.underway(), 0);
    assert!(!d[0].wake && !d[0].fx.underway);
}

/// The startup fleet of the brief: 4 working, 3 blocked and 5 anchored ships, keys 0 to 11.
fn startup_fleet() -> Vec<ShipDraw> {
    let slots: Vec<Slot> = FISHING[..4]
        .iter()
        .chain(&PIER[..3])
        .chain(&ANCHORAGE[..5])
        .copied()
        .collect();
    fleet(&slots)
}

#[test]
fn at_startup_the_fleet_sails_in_from_the_nearer_edges_and_is_in_place_within_five_seconds() {
    assert_eq!(STARTUP_SAIL_MAX_MS, 4_000);
    let slots = startup_fleet();
    let mut m = Motion::new();
    let first = step(&mut m, slots.clone(), 0);
    for (d, slot) in first.iter().zip(&slots) {
        assert_ne!(pose(d), pose(slot), "{} drawn at its slot", d.key);
        let edge = nearer_edge(slot.x, (SAIL_EDGE_LEFT, SAIL_EDGE_RIGHT));
        assert_eq!((d.x, d.y), (edge, slot.y), "{} starts off the edge", d.key);
        assert_eq!(d.mirror, edge == SAIL_EDGE_RIGHT, "{} faces in", d.key);
    }
    assert!(first.iter().any(|d| d.x == SAIL_EDGE_LEFT));
    assert!(first.iter().any(|d| d.x == SAIL_EDGE_RIGHT));
    let mut arrived = vec![None; slots.len()];
    for t in (200..=5_000).step_by(200) {
        let d = step(&mut m, slots.clone(), t);
        for (i, s) in d.iter().enumerate() {
            if *s == slots[i] && arrived[i].is_none() {
                arrived[i] = Some(t);
            }
        }
    }
    let last = arrived.iter().map(|a| a.unwrap_or(u64::MAX)).max();
    assert!(last <= Some(4_800), "all in place by {last:?}");
    assert_eq!((m.len(), m.underway(), m.ghosts()), (12, 0, 0));
}

#[test]
fn a_ship_that_comes_later_sails_in_with_the_normal_clamp() {
    let mut m = settled(&fleet(&FISHING[..1]));
    let late = vec![at(0, FISHING[0]), at(1, PIER[0])];
    let route = SeaGrid::new().route((SAIL_EDGE_LEFT, PIER[0].y), (PIER[0].x, PIER[0].y));
    let dur = duration_ms(route.len_units());
    assert!(dur > STARTUP_SAIL_MAX_MS + 200, "{dur}");
    let d = step(&mut m, late.clone(), T0);
    assert_eq!((d[1].x, d[1].y), (SAIL_EDGE_LEFT, PIER[0].y));
    assert!(d[1].fx.underway && d[1].wake);
    let d = step(&mut m, late.clone(), T0 + STARTUP_SAIL_MAX_MS);
    assert!(d[1].fx.underway, "still sailing past the startup cap");
    let p = route.at(u32::try_from(STARTUP_SAIL_MAX_MS * 1000 / dur).unwrap_or(0));
    assert_eq!(pose(&d[1]), (p.x, p.y, p.heading_left));
    assert_eq!(step(&mut m, late.clone(), T0 + dur), late);
}

#[test]
fn startup_is_the_first_call_with_a_ship_not_the_first_call() {
    let mut m = Motion::new();
    step(&mut m, Vec::new(), 0);
    let late = vec![at(1, PIER[0])];
    let route = SeaGrid::new().route((SAIL_EDGE_LEFT, PIER[0].y), (PIER[0].x, PIER[0].y));
    assert!(duration_ms(route.len_units()) > STARTUP_SAIL_MAX_MS);
    step(&mut m, late.clone(), 200);
    let d = step(&mut m, late.clone(), STARTUP_SAIL_MAX_MS);
    assert!(d[0].fx.underway, "200 ms short of the cap");
    let d = step(&mut m, late.clone(), 200 + STARTUP_SAIL_MAX_MS);
    assert_eq!(d, late, "moored at the startup cap");
}

#[test]
fn a_removed_ship_sails_off_from_its_last_pose_as_a_ghost_and_is_then_forgotten() {
    let mut gone = at(1, PIER[1]);
    gone.fx.catch = 3;
    gone.phase = 9;
    let mut m = settled(&[at(0, FISHING[11]), gone.clone()]);
    let stay = vec![at(0, FISHING[11])];
    let ghosts = m.advance(&mut stay.clone(), T0 + 200);
    assert_eq!(ghosts.len(), 1);
    let g = &ghosts[0];
    assert_eq!((g.x, g.y), (PIER[1].x, PIER[1].y), "no jump");
    assert_eq!((g.key, &g.look, g.phase), (1, &gone.look, 9));
    assert_eq!(
        g.fx,
        ShipFx {
            underway: true,
            ..ShipFx::default()
        }
    );
    assert!(g.wake && !g.cable);
    assert_eq!((m.len(), m.ghosts(), m.underway()), (1, 1, 0));
    let route = SeaGrid::new().route((PIER[1].x, PIER[1].y), (SAIL_EDGE_RIGHT, PIER[1].y));
    let dur = duration_ms(route.len_units());
    for t in (200..200 + dur).step_by(200) {
        let g = m.advance(&mut stay.clone(), T0 + t);
        let p = route.at(u32::try_from((t - 200) * 1000 / dur).unwrap_or(0));
        assert_eq!(pose(&g[0]), (p.x, p.y, p.heading_left), "t {t}");
    }
    assert_eq!(m.advance(&mut stay.clone(), T0 + 200 + dur), []);
    assert_eq!((m.len(), m.ghosts()), (1, 0));
}

#[test]
fn a_ghost_waiting_for_a_route_keeps_its_last_pose_and_effects_cleared() {
    let mut m = settled(&fleet(&ANCHORAGE[..5]));
    let ghosts = m.advance(&mut Vec::new(), T0 + 200);
    assert_eq!(ghosts.len(), 5);
    let waiting: Vec<&ShipDraw> = ghosts.iter().filter(|g| !g.fx.underway).collect();
    assert_eq!(waiting.len(), 2, "three routes a call");
    for g in waiting {
        let slot = ANCHORAGE[usize::try_from(g.key).unwrap_or(0)];
        assert_eq!(pose(g), pose(&at(g.key, slot)));
        assert!(g.wake && !g.cable);
    }
}

#[test]
fn a_ship_removed_mid_voyage_stays_underway_while_its_ghost_waits_for_a_route() {
    let home = fleet(&[FISHING[11], FISHING[6], FISHING[9], FISHING[2]]);
    let mut m = settled(&home);
    let mut bound = home.clone();
    bound[3] = at(3, PIER[1]);
    step(&mut m, bound, T0 + 200);
    let route = SeaGrid::new().route((FISHING[2].x, FISHING[2].y), (PIER[1].x, PIER[1].y));
    let dur = duration_ms(route.len_units());
    let p = route.at(u32::try_from(200 * 1000 / dur).unwrap_or(0));
    let mut moved = fleet(&[ANCHORAGE[8], ANCHORAGE[4], ANCHORAGE[0]]);
    let ghosts = m.advance(&mut moved, T0 + 400);
    assert_eq!(
        m.underway(),
        3,
        "the three routes of the call go to the older keys"
    );
    assert_eq!(ghosts.len(), 1);
    let g = &ghosts[0];
    assert_eq!((g.key, g.x, g.y, g.mirror), (3, p.x, p.y, p.heading_left));
    assert_eq!(
        g.fx,
        ShipFx {
            underway: true,
            ..ShipFx::default()
        }
    );
    let next = m.advance(&mut moved, T0 + 600);
    assert_eq!((next[0].x, next[0].y), (p.x, p.y), "it sets off from there");
    assert!(next[0].fx.underway);
}

#[test]
fn one_ship_sails_off_and_one_sails_in_in_the_same_tick() {
    let mut m = settled(&fleet(&ANCHORAGE));
    let mut swapped = fleet(&ANCHORAGE);
    swapped[2] = at(12, ANCHORAGE[2]); // North-west, so it comes in from the west edge.
    let ghosts = m.advance(&mut swapped, T0 + 200);
    assert_eq!(ghosts.len(), 1);
    assert_eq!(ghosts[0].key, 2);
    assert_eq!(m.underway(), 1);
    assert!(swapped[2].fx.underway && ghosts[0].fx.underway);
    assert_eq!(swapped[2].x, SAIL_EDGE_LEFT);
    assert_eq!((m.len(), m.ghosts()), (12, 1));
}

#[test]
fn a_ghost_whose_key_returns_sails_on_from_where_it_is() {
    let both = vec![at(0, FISHING[11]), at(1, ANCHORAGE[0])];
    let mut alone = vec![at(0, FISHING[11])];
    let mut twin = settled(&both);
    twin.advance(&mut alone.clone(), T0 + 200);
    let would_be = twin.advance(&mut alone.clone(), T0 + 1_200);
    let mut m = settled(&both);
    m.advance(&mut alone, T0 + 200);
    let mut back = vec![at(0, FISHING[11]), at(1, ANCHORAGE[10])];
    assert_eq!(m.advance(&mut back, T0 + 1_200), [], "no ghost");
    assert_eq!((back[1].x, back[1].y), (would_be[0].x, would_be[0].y));
    assert_ne!((back[1].x, back[1].y), (ANCHORAGE[0].x, ANCHORAGE[0].y));
    assert_eq!((m.ghosts(), m.len(), m.underway()), (0, 2, 1));
    let route = SeaGrid::new().route((back[1].x, back[1].y), (ANCHORAGE[10].x, ANCHORAGE[10].y));
    let dur = duration_ms(route.len_units());
    let fresh = vec![at(0, FISHING[11]), at(1, ANCHORAGE[10])];
    let end = step(&mut m, fresh.clone(), T0 + 1_200 + dur - 200);
    assert!(end[1].fx.underway, "200 ms short");
    let end = step(&mut m, fresh, T0 + 1_200 + dur);
    assert_eq!(end, vec![at(0, FISHING[11]), at(1, ANCHORAGE[10])]);
}

#[test]
fn at_most_twelve_ghosts_sail_off_and_the_oldest_goes_first() {
    assert_eq!(MAX_GHOSTS, 12);
    let mut thirteen = fleet(&ANCHORAGE);
    thirteen.push(at(12, FISHING[11]));
    let mut m = settled(&thirteen);
    let first = m.advance(&mut [thirteen[0].clone()], T0 + 200);
    assert_eq!((first.len(), m.ghosts()), (12, 12));
    let later = m.advance(&mut Vec::new(), T0 + 400);
    assert_eq!((later.len(), m.ghosts()), (12, 12));
    assert!(later.iter().any(|g| g.key == 0), "the newest ghost stays");
    assert!(
        !later.iter().any(|g| g.key == 1),
        "the oldest, key 1, is gone"
    );
    let mut all_at_once = settled(&thirteen);
    let ghosts = all_at_once.advance(&mut Vec::new(), T0 + 200);
    assert_eq!((ghosts.len(), all_at_once.ghosts()), (12, 12));
    assert!(!ghosts.iter().any(|g| g.key == 0), "ties go by key");
}

#[test]
fn the_nearer_edge_is_left_up_to_the_middle_and_right_past_it() {
    let (l, r) = (SAIL_EDGE_LEFT, SAIL_EDGE_RIGHT);
    assert_eq!(nearer_edge(Fx::midpoint(l, r), (l, r)), l);
    assert_eq!(nearer_edge(Fx::midpoint(l, r) + 1, (l, r)), r);
    assert_eq!(nearer_edge(fx(-62), (l, r)), l);
    assert_eq!(nearer_edge(fx(290), (l, r)), r);
}
