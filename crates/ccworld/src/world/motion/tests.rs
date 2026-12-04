use super::*;
use crate::world::effects::ShipFx;
use crate::world::layout::{ANCHORAGE, FISHING, PIER, Slot};
use crate::world::ship::{FLAG_BLOCKED, Rig, Sails, ShipLook};

fn look(flag: Option<ccworld_term::Rgb>) -> ShipLook {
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
fn at(key: u64, slot: Slot) -> ShipDraw {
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
fn fleet(slots: &[Slot]) -> Vec<ShipDraw> {
    (0..).zip(slots).map(|(key, &s)| at(key, s)).collect()
}

/// Where and which way a drawn ship lies.
fn pose(d: &ShipDraw) -> (Fx, Fx, bool) {
    (d.x, d.y, d.mirror)
}

/// `draws` advanced at `t_ms`, returned.
fn step(m: &mut Motion, mut draws: Vec<ShipDraw>, t_ms: u64) -> Vec<ShipDraw> {
    m.advance(&mut draws, t_ms);
    draws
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
fn a_new_ship_lies_at_its_slot_and_a_settled_one_stays_untouched() {
    let mut m = Motion::new();
    assert!(m.is_empty());
    let first = vec![at(1, FISHING[0]), at(2, PIER[3])];
    assert_eq!(step(&mut m, first.clone(), 0), first);
    assert_eq!(step(&mut m, first.clone(), 200), first);
    assert_eq!((m.len(), m.underway()), (2, 0));
    assert!(!m.is_empty());
}

#[test]
fn a_ship_sails_from_its_old_slot_to_its_new_berth_along_the_route() {
    let mut m = Motion::new();
    step(&mut m, vec![at(1, FISHING[8])], 0);
    let mut berth = at(1, PIER[2]);
    berth.look = look(Some(FLAG_BLOCKED));
    let route = SeaGrid::new().route((FISHING[8].x, FISHING[8].y), (PIER[2].x, PIER[2].y));
    let dur = duration_ms(route.len_units());
    assert!(dur > 2_000 && dur < 5_000, "{dur}");
    let first = step(&mut m, vec![berth.clone()], 1_000);
    assert_eq!(
        first[0].look, berth.look,
        "the new look from the first frame"
    );
    assert_eq!((first[0].x, first[0].y), (FISHING[8].x, FISHING[8].y));
    for t in (0..dur).step_by(200) {
        let d = step(&mut m, vec![berth.clone()], 1_000 + t);
        let p = route.at(u32::try_from(t * 1000 / dur).unwrap_or(0));
        assert_eq!(pose(&d[0]), (p.x, p.y, p.heading_left), "t {t}");
        assert!(d[0].wake && d[0].fx.underway && !d[0].cable, "t {t}");
        assert_eq!(d[0].look, berth.look);
        assert_eq!(m.underway(), 1);
    }
    let last = step(&mut m, vec![berth.clone()], 1_000 + dur - 200);
    assert_ne!(pose(&last[0]), pose(&berth), "still sailing 200 ms short");
    for t in [dur, dur + 200, dur + 60_000] {
        let d = step(&mut m, vec![berth.clone()], 1_000 + t);
        assert_eq!(d, vec![berth.clone()], "t {t}");
        assert_eq!(m.underway(), 0);
    }
}

#[test]
fn a_ship_underway_faces_the_way_it_sails() {
    let mut m = Motion::new();
    step(&mut m, vec![at(1, FISHING[9])], 0);
    let route = SeaGrid::new().route((FISHING[9].x, FISHING[9].y), (PIER[0].x, PIER[0].y));
    let dur = duration_ms(route.len_units());
    let mut facings = Vec::new();
    for t in (0..dur).step_by(200) {
        let d = step(&mut m, vec![at(1, PIER[0])], t);
        let p = route.at(u32::try_from(t * 1000 / dur).unwrap_or(0));
        assert_eq!(d[0].mirror, p.heading_left, "t {t}");
        facings.push(d[0].mirror);
    }
    assert!(facings.contains(&true), "sails west from the east grounds");
    assert!(!PIER[0].mirror && FISHING[9].mirror);
}

#[test]
fn a_retarget_halfway_starts_the_new_route_where_the_ship_is() {
    let mut m = Motion::new();
    step(&mut m, vec![at(1, FISHING[0])], 0);
    step(&mut m, vec![at(1, PIER[2])], 0);
    let mut other = Motion::new();
    step(&mut other, vec![at(1, FISHING[0])], 0);
    step(&mut other, vec![at(1, PIER[2])], 0);
    let before = step(&mut other, vec![at(1, PIER[2])], 1_200);
    let after = step(&mut m, vec![at(1, ANCHORAGE[4])], 1_200);
    assert_eq!((after[0].x, after[0].y), (before[0].x, before[0].y));
    assert_ne!((after[0].x, after[0].y), (FISHING[0].x, FISHING[0].y));
    let route = SeaGrid::new().route((before[0].x, before[0].y), (ANCHORAGE[4].x, ANCHORAGE[4].y));
    assert_eq!(
        after[0].mirror,
        route.at(0).heading_left,
        "turns to its new course"
    );
    let dur = duration_ms(route.len_units());
    let d = step(&mut m, vec![at(1, ANCHORAGE[4])], 1_200 + dur / 2);
    let p = route.at(u32::try_from((dur / 2) * 1000 / dur).unwrap_or(0));
    assert_eq!(pose(&d[0]), (p.x, p.y, p.heading_left));
    let end = step(&mut m, vec![at(1, ANCHORAGE[4])], 1_200 + dur);
    assert_eq!(end, vec![at(1, ANCHORAGE[4])]);
}

#[test]
fn a_retarget_after_arriving_starts_from_the_berth_it_reached() {
    let mut m = Motion::new();
    step(&mut m, vec![at(1, FISHING[0])], 0);
    step(&mut m, vec![at(1, PIER[2])], 0);
    // The voyage ends by 5 s; this call is the first to see it, and the ship turns at once.
    let d = step(&mut m, vec![at(1, ANCHORAGE[4])], 9_000);
    let route = SeaGrid::new().route((PIER[2].x, PIER[2].y), (ANCHORAGE[4].x, ANCHORAGE[4].y));
    let head = route.at(0);
    assert_eq!(pose(&d[0]), (PIER[2].x, PIER[2].y, head.heading_left));
    assert_eq!((head.x, head.y), (PIER[2].x, PIER[2].y));
    assert_eq!(m.underway(), 1);
}

#[test]
fn at_most_three_routes_are_planned_a_call_and_waiting_ships_stay_put() {
    let mut m = Motion::new();
    let from: Vec<ShipDraw> = fleet(&FISHING[..7]);
    step(&mut m, from.clone(), 0);
    let to: Vec<ShipDraw> = fleet(&ANCHORAGE[..7]);
    let mut sailing = Vec::new();
    for (call, want) in [(1_u64, 3), (2, 6), (3, 7)] {
        let d = step(&mut m, to.clone(), call * 200);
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
    let mut m = Motion::new();
    let from: Vec<ShipDraw> = fleet(&FISHING[..7]);
    step(&mut m, from.clone(), 0);
    let mut d = from.clone();
    d[3..].clone_from_slice(&fleet(&ANCHORAGE[..7])[3..]);
    step(&mut m, d.clone(), 200);
    d[..3].clone_from_slice(&fleet(&ANCHORAGE[..3]));
    // Ship 6 has waited since 200; ships 0 to 2 changed at 400, so 6 goes before 2.
    let later = step(&mut m, d, 400);
    let moving: Vec<u64> = later
        .iter()
        .filter(|s| s.fx.underway)
        .map(|s| s.key)
        .collect();
    assert_eq!(moving, [0, 1, 3, 4, 5, 6]);
    assert_eq!(pose(&later[2]), pose(&from[2]));
}

#[test]
fn a_ship_missing_from_a_call_is_forgotten_and_the_same_inputs_give_the_same_poses() {
    let mut a = Motion::new();
    let mut b = Motion::new();
    for t in [0, 200] {
        step(&mut a, vec![at(1, FISHING[0]), at(2, FISHING[1])], t);
        step(&mut b, vec![at(1, FISHING[0]), at(2, FISHING[1])], t);
    }
    assert_eq!(a.len(), 2);
    for t in (400..3_000).step_by(200) {
        let da = step(&mut a, vec![at(1, PIER[0]), at(2, ANCHORAGE[0])], t);
        let db = step(&mut b, vec![at(1, PIER[0]), at(2, ANCHORAGE[0])], t);
        assert_eq!(da, db, "t {t}");
    }
    step(&mut a, vec![at(2, ANCHORAGE[0])], 3_000);
    assert_eq!((a.len(), a.underway()), (1, 1));
    // Back after being forgotten, it is new again: placed at its slot.
    let back = step(&mut a, vec![at(1, PIER[0]), at(2, ANCHORAGE[0])], 3_200);
    assert_eq!(back[0], at(1, PIER[0]));
    step(&mut a, Vec::new(), 3_400);
    assert!(a.is_empty());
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
    let mut m = Motion::new();
    step(&mut m, fleet(&FISHING[..4]), 0);
    step(&mut m, fleet(&ANCHORAGE[..4]), 200);
    assert_eq!(m.underway(), 3, "the fourth waits for a route");
    let mut back = fleet(&ANCHORAGE[..3]);
    back.push(at(3, FISHING[3]));
    let d = step(&mut m, back, 400);
    assert_eq!(m.underway(), 3);
    assert_eq!(pose(&d[3]), pose(&at(3, FISHING[3])));
    assert!(!d[3].fx.underway && !d[3].wake && d[3].cable);
}

#[test]
fn a_changed_facing_at_the_same_place_shows_at_once_without_a_voyage() {
    let mut m = Motion::new();
    step(&mut m, fleet(&FISHING[..1]), 0);
    let mut flipped = at(0, FISHING[0]);
    flipped.mirror = !flipped.mirror;
    let d = step(&mut m, vec![flipped.clone()], 200);
    assert_eq!(pose(&d[0]), pose(&flipped));
    assert_eq!(m.underway(), 0);
    assert!(!d[0].wake && !d[0].fx.underway);
}
