use std::collections::BTreeSet;

use ccworld_term::Rgb;

use super::*;
use crate::model::types::{BlockReason, Context};
use crate::world::effects::ShipFx;
use crate::world::layout::{CALM, FISHING, PIER, URGENT};

fn session(id: &str, activity: Activity) -> Session {
    Session {
        id: id.to_string(),
        pid: 1,
        cwd: "/w".into(),
        name: id.to_string(),
        activity,
        model: None,
        branch: None,
        context: None,
        tokens_per_sec: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: None,
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
        cache: None,
    }
}

fn blocked(since_ms: u64) -> Activity {
    Activity::Blocked {
        reason: BlockReason::Question,
        since_ms,
    }
}

fn view(ships: Vec<Session>) -> FleetView {
    FleetView {
        total: ships.len(),
        ships,
        ..FleetView::default()
    }
}

/// By then a ship first drawn at 0 has sailed in and lies in its slot.
const SETTLED: u64 = 6_000;

/// The one ship of a session in `activity`, once it lies in its slot.
fn one(activity: Activity) -> Placed {
    let mut harbour = Harbour::default();
    let v = view(vec![session("a", activity)]);
    ship_draws(&v, &mut harbour, 0);
    let mut found = ship_draws(&v, &mut harbour, SETTLED);
    assert_eq!((found.placed.len(), found.ghosts.len()), (1, 0));
    found.placed.remove(0)
}

/// Sails, flag, masthead, wake, cable.
type Summary = (Sails, Option<Rgb>, Option<Rgb>, bool, bool);

fn summary(p: &Placed) -> Summary {
    let l = &p.draw.look;
    (l.sails, l.flag, l.masthead, p.draw.wake, p.draw.cable)
}

#[test]
fn working_sets_sails_with_a_wake() {
    let p = one(Activity::Working);
    assert_eq!(summary(&p), (Sails::Set, None, None, true, false));
}

#[test]
fn blocked_shows_half_sails_and_a_yellow_flag() {
    let p = one(blocked(1));
    assert_eq!(
        summary(&p),
        (Sails::Half, Some(FLAG_BLOCKED), None, false, false)
    );
}

#[test]
fn done_furls_with_a_gold_lantern_and_lies_at_the_dock_without_a_cable() {
    let p = one(Activity::Done { since_ms: 1 });
    assert_eq!(
        summary(&p),
        (Sails::Furled, None, Some(LANTERN_DONE), false, false)
    );
}

#[test]
fn anchored_furls_and_lies_at_the_dock_without_a_cable() {
    let p = one(Activity::Anchored { since_ms: 1 });
    assert_eq!(summary(&p), (Sails::Furled, None, None, false, false));
}

#[test]
fn limited_furls_and_lies_at_the_dock_without_a_cable() {
    let p = one(Activity::Limited {
        resets_at_s: 9,
        since_ms: 1,
    });
    assert_eq!(summary(&p), (Sails::Furled, None, None, false, false));
}

/// A new session that errored lies in the anchorage, and so rides at a cable.
#[test]
fn error_shows_half_sails_and_a_red_flag() {
    let p = one(Activity::Error {
        message: "x".into(),
        since_ms: 1,
    });
    assert_eq!(
        summary(&p),
        (Sails::Half, Some(FLAG_ERROR), None, false, true)
    );
}

#[test]
fn only_a_ship_in_the_anchorage_rides_at_a_cable() {
    let ships: Vec<Session> = (0..=CALM.len())
        .map(|i| session(&format!("s{i}"), Activity::Anchored { since_ms: 1 }))
        .collect();
    let cables = |ships: Vec<Session>| -> Vec<bool> {
        let (v, mut harbour) = (view(ships), Harbour::default());
        // Each call plans only a few voyages, so give the fifth ship's time to begin and end.
        for t in [0, 200, 400, 600] {
            ship_draws(&v, &mut harbour, t);
        }
        let settled = ship_draws(&v, &mut harbour, 60_000).placed;
        settled.iter().map(|p| p.draw.cable).collect()
    };
    // Four berths at the calm dock; the fifth ship waits in the anchorage.
    let mut want = vec![false; CALM.len()];
    want.push(true);
    assert_eq!(cables(ships), want);
    let urgent: Vec<Session> = (0..=URGENT.len())
        .map(|i| session(&format!("b{i}"), blocked(1)))
        .collect();
    let mut want = vec![false; URGENT.len()];
    want.push(true);
    assert_eq!(cables(urgent), want);
}

fn with_context(used: u64, point: Option<u64>) -> ShipLook {
    let mut s = session("a", Activity::Working);
    s.context = Some(Context {
        used_tokens: used,
        point_tokens: point,
    });
    ship_look(&s)
}

#[test]
fn ports_turn_red_at_ninety_percent() {
    let l = with_context(89, Some(100));
    assert_eq!((l.ports_lit, l.ports_red), (89 * 256 / 100, false));
    let l = with_context(90, Some(100));
    assert_eq!((l.ports_lit, l.ports_red), (90 * 256 / 100, true));
}

#[test]
fn ports_without_a_point_or_context_are_dark() {
    let l = with_context(500, None);
    assert_eq!((l.ports_lit, l.ports_red), (0, false));
    let l = ship_look(&session("a", Activity::Working));
    assert_eq!((l.ports_lit, l.ports_red), (0, false));
}

#[test]
fn ports_saturate_at_all_lit() {
    let l = with_context(150, Some(100));
    assert_eq!((l.ports_lit, l.ports_red), (256, true));
}

#[test]
fn rigs_follow_the_model_name() {
    let r = rig_for_model;
    assert_eq!(r(Some("claude-opus-4-7")), Rig::Ship);
    assert_eq!(r(Some("Fable-5")), Rig::Ship);
    assert_eq!(r(Some("claude-sonnet-5")), Rig::Brig);
    assert_eq!(r(Some("claude-haiku-5-5")), Rig::Sloop);
    assert_eq!(r(Some("gpt")), Rig::Brig);
    assert_eq!(r(None), Rig::Brig);
}

#[test]
fn states_map_to_areas_and_an_error_keeps_its_place() {
    let areas: Vec<_> = [
        Activity::Working,
        blocked(1),
        Activity::Done { since_ms: 1 },
        Activity::Anchored { since_ms: 1 },
        Activity::Limited {
            resets_at_s: 1,
            since_ms: 1,
        },
        Activity::Error {
            message: "x".into(),
            since_ms: 1,
        },
    ]
    .iter()
    .map(area_for)
    .collect();
    assert_eq!(
        areas,
        [
            Some(Area::Fishing),
            Some(Area::Pier),
            Some(Area::Calm),
            Some(Area::Calm),
            Some(Area::Calm),
            None
        ]
    );
}

#[test]
fn only_a_done_ship_arrives_with_rank() {
    assert_eq!(arrival_rank(&Activity::Done { since_ms: 1 }), 1);
    assert_eq!(arrival_rank(&Activity::Anchored { since_ms: 1 }), 0);
    assert_eq!(arrival_rank(&Activity::Working), 0);
    assert_eq!(arrival_rank(&blocked(1)), 0);
}

#[test]
fn the_seed_is_fnv1a() {
    assert_eq!(seed_for(""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(seed_for("abc"), 0xe71f_a219_0541_574b);
}

#[test]
fn the_phase_comes_from_the_seed() {
    let p = one(Activity::Working);
    let want = i32::try_from(seed_for("a") % 1608).unwrap_or(-1);
    assert_eq!(p.draw.phase, want);
    assert_eq!(p.draw.look.seed, seed_for("a"));
}

#[test]
fn full_fishing_grounds_leave_the_thirteenth_ship_out_and_indices_stay_right() {
    let ships: Vec<Session> = (0..=FISHING.len())
        .map(|i| session(&format!("s{i}"), Activity::Working))
        .collect();
    let mut harbour = Harbour::default();
    let placed = ship_draws(&view(ships), &mut harbour, 0).placed;
    assert_eq!(placed.len(), FISHING.len());
    let idx: BTreeSet<usize> = placed.iter().map(|p| p.ship_idx).collect();
    assert_eq!(idx.len(), FISHING.len());
    for p in &placed {
        assert_eq!(p.draw.look.seed, seed_for(&format!("s{}", p.ship_idx)));
    }
}

#[test]
fn a_ship_past_the_cap_holds_no_slot_and_sails_off_when_it_loses_its_place() {
    let mut ships: Vec<Session> = (0..4)
        .map(|i| session(&format!("w{i}"), Activity::Working))
        .collect();
    let mut shown = view(ships.clone());
    let mut harbour = Harbour::default();
    ship_draws(&shown, &mut harbour, 0);
    let found = ship_draws(&shown, &mut harbour, SETTLED);
    assert_eq!((found.placed.len(), found.ghosts.len()), (4, 0));
    // `w1` goes past the cap: it is still in the view, but nothing is placed for it.
    shown.hidden.insert("w1".to_owned());
    let found = ship_draws(&shown, &mut harbour, SETTLED + 200);
    let idx: Vec<usize> = found.placed.iter().map(|p| p.ship_idx).collect();
    assert_eq!(idx, [0, 2, 3], "indices still point into view.ships");
    assert_eq!(found.ghosts.len(), 1, "it sails off like an ended session");
    // Its berth is free, so a ship that comes in can take it.
    ships.push(session("w4", Activity::Working));
    let mut more = view(ships);
    more.hidden.insert("w1".to_owned());
    let found = ship_draws(&more, &mut harbour, SETTLED + 400);
    assert_eq!(found.placed.len(), 4);
    assert!(found.placed.iter().all(|p| p.ship_idx != 1));
}

#[test]
fn hidden_ships_do_not_fill_a_zone() {
    let ships: Vec<Session> = (0..=FISHING.len())
        .map(|i| session(&format!("s{i}"), Activity::Working))
        .collect();
    let mut v = view(ships);
    v.hidden.insert("s0".to_owned());
    let mut harbour = Harbour::default();
    let placed = ship_draws(&v, &mut harbour, 0).placed;
    // Thirteen working ships, one hidden: all twelve slots go to the drawn ones.
    assert_eq!(placed.len(), FISHING.len());
    assert!(placed.iter().all(|p| p.ship_idx != 0));
}

#[test]
fn an_unplaced_ship_does_not_shift_later_indices() {
    let mut ships: Vec<Session> = (0..FISHING.len())
        .map(|i| session(&format!("s{i}"), Activity::Working))
        .collect();
    ships.push(session("late", Activity::Working));
    ships.push(session("b", blocked(99)));
    let mut harbour = Harbour::default();
    let placed = ship_draws(&view(ships), &mut harbour, 0).placed;
    assert_eq!(placed.last().map(|p| p.ship_idx), Some(FISHING.len() + 1));
    assert!(placed.iter().all(|p| p.ship_idx != FISHING.len()));
}

#[test]
fn an_error_ship_keeps_its_slot_across_calls() {
    let mut harbour = Harbour::default();
    let calm = view(vec![session("a", blocked(1))]);
    ship_draws(&calm, &mut harbour, 0);
    let first = ship_draws(&calm, &mut harbour, SETTLED).placed;
    let err = Activity::Error {
        message: "x".into(),
        since_ms: 2,
    };
    let second = ship_draws(
        &view(vec![session("a", err.clone())]),
        &mut harbour,
        SETTLED + 200,
    );
    let third = ship_draws(&view(vec![session("a", err)]), &mut harbour, SETTLED + 400);
    assert!(
        PIER.iter()
            .any(|s| (s.x, s.y) == (first[0].draw.x, first[0].draw.y))
    );
    for p in [&second.placed[0], &third.placed[0]] {
        assert_eq!((p.draw.x, p.draw.y), (first[0].draw.x, first[0].draw.y));
        assert!(!p.draw.fx.underway);
    }
}

#[test]
fn slot_mirror_and_label_side_reach_the_draw() {
    let placed = [one(Activity::Working)];
    let slot = FISHING
        .iter()
        .find(|s| s.x == placed[0].draw.x && s.y == placed[0].draw.y);
    assert!(slot.is_some(), "a working ship lies in a fishing slot");
    let slot = slot.copied().unwrap_or(FISHING[0]);
    assert_eq!(placed[0].draw.mirror, slot.mirror);
    assert_eq!(placed[0].label_above, slot.label_above);
}

fn spot(ships: Vec<Session>, selected: Option<&str>) -> Option<usize> {
    spotlight_target(&view(ships), selected, |_| true)
}

#[test]
fn the_spotlight_passes_over_a_blocked_ship_not_seen() {
    let v = view(vec![
        session("a", blocked(9)),
        session("w", Activity::Working),
        session("b", blocked(5)),
    ]);
    assert_eq!(spotlight_target(&v, Some("b"), |_| true), Some(2));
    assert_eq!(spotlight_target(&v, Some("b"), |i| i != 2), Some(0));
    assert_eq!(spotlight_target(&v, None, |i| i != 2), Some(0));
    assert_eq!(spotlight_target(&v, Some("a"), |i| i != 0), Some(2));
    assert_eq!(spotlight_target(&v, None, |i| i == 1), None);
}

#[test]
fn the_spotlight_prefers_the_selected_blocked_ship() {
    let ships = vec![session("a", blocked(5)), session("b", blocked(9))];
    assert_eq!(spot(ships, Some("b")), Some(1));
}

#[test]
fn the_spotlight_falls_to_the_longest_waiting() {
    let ships = vec![
        session("a", blocked(9)),
        session("w", Activity::Working),
        session("b", blocked(5)),
    ];
    assert_eq!(spot(ships.clone(), Some("w")), Some(2));
    assert_eq!(spot(ships.clone(), Some("zzz")), Some(2));
    assert_eq!(spot(ships, None), Some(2));
}

#[test]
fn the_spotlight_is_dark_without_a_blocked_ship() {
    let limited = Activity::Limited {
        resets_at_s: 1,
        since_ms: 0,
    };
    let ships = vec![
        session("a", limited),
        session("b", Activity::Done { since_ms: 1 }),
    ];
    assert_eq!(spot(ships, Some("a")), None);
}

#[test]
fn every_placed_ship_carries_its_key_and_its_effects() {
    let mut harbour = Harbour::default();
    let calm = vec![session("a", Activity::Working), session("b", blocked(1))];
    ship_draws(&view(calm.clone()), &mut harbour, 0);
    ship_draws(&view(calm), &mut harbour, SETTLED);
    let mut busy = session("a", Activity::Working);
    busy.tokens_per_sec = 95;
    busy.subagents = 3;
    let burning = Activity::Error {
        message: "x".into(),
        since_ms: 1_500,
    };
    let v = view(vec![busy, session("b", burning)]);
    ship_draws(&v, &mut harbour, SETTLED + 2_000);
    let placed = ship_draws(&v, &mut harbour, SETTLED + 2_600).placed;
    let keys: Vec<u64> = placed.iter().map(|p| p.draw.key).collect();
    assert_eq!(keys, [seed_for("a"), seed_for("b")]);
    let fx: Vec<ShipFx> = placed.iter().map(|p| p.draw.fx).collect();
    let quiet = ShipFx {
        pre_lit: 256,
        ..ShipFx::default()
    };
    let want = [
        ShipFx {
            catch: 3,
            subagents: 3,
            ..quiet
        },
        ShipFx {
            error_ms: Some(600),
            ..quiet
        },
    ];
    assert_eq!(fx, want);
    assert_eq!(harbour.fx.len(), 2);
    let gone = ship_draws(&view(Vec::new()), &mut harbour, SETTLED + 3_000);
    assert_eq!(harbour.fx.len(), 0);
    assert_eq!((gone.placed.len(), gone.ghosts.len()), (0, 2));
}

#[test]
fn a_resize_puts_working_ships_in_their_spread_slots_at_once_without_sailing() {
    let ships: Vec<Session> = (0..4)
        .map(|i| session(&format!("w{i}"), Activity::Working))
        .collect();
    let v = view(ships);
    let mut harbour = Harbour::default();
    for at in (0..=SETTLED).step_by(200) {
        ship_draws(&v, &mut harbour, at);
    }
    let small = ship_draws(&v, &mut harbour, SETTLED + 200).placed;
    assert_eq!(harbour.motion.underway(), 0);
    let big = View::sized(272, 80);
    harbour.resize(&big);
    let found = ship_draws(&v, &mut harbour, SETTLED + 400);
    assert_eq!(harbour.motion.underway(), 0, "nothing sails on a resize");
    assert_eq!(found.ghosts.len(), 0);
    let slots = crate::world::layout::fishing_slots(&big);
    for (i, (p, before)) in found.placed.iter().zip(&small).enumerate() {
        let slot = slots[i];
        assert_eq!(
            (p.draw.x, p.draw.y),
            (slot.x, slot.y),
            "ship {i} lies in its new slot"
        );
        assert_ne!((p.draw.x, p.draw.y), (before.draw.x, before.draw.y));
        assert_eq!(
            p.berth,
            (slot.x, slot.row),
            "the walk sees the row, not the moved y"
        );
    }
    harbour.resize(&View::new(1));
    let back = ship_draws(&v, &mut harbour, SETTLED + 600).placed;
    assert_eq!(harbour.motion.underway(), 0);
    assert_eq!(back, small);
}
