use std::collections::BTreeSet;

use ccworld_term::Rgb;

use super::*;
use crate::model::types::{BlockReason, Context};
use crate::world::effects::ShipFx;
use crate::world::fixed::fx;
use crate::world::geo::CX;
use crate::world::layout::{ANCHORAGE, CALM, FISHING, FISHING_PITCH, PIER};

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
        tokens_per_min: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: None,
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
        cache: None,
        sign_ms: None,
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
fn done_furls_with_a_gold_lantern_tied_up_at_the_gray_dock() {
    let p = one(Activity::Done { since_ms: 1 });
    assert_eq!(
        summary(&p),
        (Sails::Furled, None, Some(LANTERN_DONE), false, false)
    );
    assert_eq!((p.draw.x, p.draw.y), (CALM[0].x, CALM[0].y));
}

#[test]
fn anchored_furls_tied_up_at_the_gray_dock() {
    let p = one(Activity::Anchored { since_ms: 1 });
    assert_eq!(summary(&p), (Sails::Furled, None, None, false, false));
    assert_eq!((p.draw.x, p.draw.y), (CALM[0].x, CALM[0].y));
}

#[test]
fn limited_furls_tied_up_at_the_gray_dock() {
    let p = one(Activity::Limited {
        resets_at_s: 9,
        since_ms: 1,
    });
    assert_eq!(summary(&p), (Sails::Furled, None, None, false, false));
    assert_eq!((p.draw.x, p.draw.y), (CALM[0].x, CALM[0].y));
}

#[test]
fn only_a_ship_waiting_offshore_for_a_berth_rides_at_anchor() {
    let done = |i: usize| session(&format!("d{i}"), Activity::Done { since_ms: 1 });
    let mut ships: Vec<Session> = (0..=CALM.len()).map(done).collect();
    ships.push(session("b", blocked(1)));
    let v = view(ships);
    let mut harbour = Harbour::default();
    ship_draws(&v, &mut harbour, 0);
    ship_draws(&v, &mut harbour, SETTLED);
    ship_draws(&v, &mut harbour, 2 * SETTLED);
    // Eight ships set off over three frames (`ROUTES_PER_TICK`), so a fourth finds all in.
    let placed = ship_draws(&v, &mut harbour, 3 * SETTLED).placed;
    let cabled: Vec<usize> = placed
        .iter()
        .filter(|p| p.draw.cable)
        .map(|p| p.ship_idx)
        .collect();
    assert_eq!(cabled, [CALM.len()]);
    let waiting = &placed[CALM.len()].draw;
    assert_eq!((waiting.x, waiting.y), (ANCHORAGE[0].x, ANCHORAGE[0].y));
    let tied = &placed[CALM.len() + 1].draw;
    assert_eq!((tied.x, tied.y), (PIER[0].x, PIER[0].y));
}

#[test]
fn error_shows_half_sails_and_a_red_flag() {
    let p = one(Activity::Error {
        message: "x".into(),
        since_ms: 1,
    });
    assert_eq!(
        summary(&p),
        (Sails::Half, Some(FLAG_ERROR), None, false, false)
    );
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
fn zones_map_to_areas() {
    assert_eq!(area_for(Zone::Fishing), Area::Fishing);
    assert_eq!(area_for(Zone::Anchorage), Area::Calm);
    assert_eq!(area_for(Zone::Pier), Area::Pier);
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
fn a_full_pier_and_anchorage_leave_the_next_ship_out_and_indices_stay_right() {
    let room = PIER.len() + ANCHORAGE.len();
    let ships: Vec<Session> = (0..=room)
        .map(|i| session(&format!("s{i}"), blocked(i as u64)))
        .collect();
    let mut harbour = Harbour::default();
    let placed = ship_draws(&view(ships), &mut harbour, 0).placed;
    assert_eq!(placed.len(), room);
    let idx: BTreeSet<usize> = placed.iter().map(|p| p.ship_idx).collect();
    assert_eq!(idx, (0..room).collect());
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
    let ships: Vec<Session> = (0..=PIER.len())
        .map(|i| session(&format!("s{i}"), blocked(i as u64)))
        .collect();
    let mut v = view(ships);
    v.hidden.insert("s0".to_owned());
    let mut harbour = Harbour::default();
    let placed = ship_draws(&v, &mut harbour, 0).placed;
    // Nine blocked ships, one hidden: all eight berths go to the drawn ones.
    assert_eq!(placed.len(), PIER.len());
    assert!(placed.iter().all(|p| p.ship_idx != 0));
}

#[test]
fn an_unplaced_ship_does_not_shift_later_indices() {
    let room = PIER.len() + ANCHORAGE.len();
    let mut ships: Vec<Session> = (0..room)
        .map(|i| session(&format!("s{i}"), blocked(i as u64)))
        .collect();
    ships.push(session("late", blocked(99)));
    ships.push(session("w", Activity::Working));
    let mut harbour = Harbour::default();
    let placed = ship_draws(&view(ships), &mut harbour, 0).placed;
    assert_eq!(placed.last().map(|p| p.ship_idx), Some(room + 1));
    assert!(placed.iter().all(|p| p.ship_idx != room));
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
fn slot_mirror_reaches_the_draw_and_a_fishing_ship_has_the_pitch_of_its_two_columns() {
    let placed = [one(Activity::Working)];
    let slot = FISHING
        .iter()
        .find(|s| s.x == placed[0].draw.x && s.y == placed[0].draw.y);
    assert!(slot.is_some(), "a working ship lies in a fishing slot");
    let slot = slot.copied().unwrap_or(FISHING[0]);
    assert_eq!(placed[0].draw.mirror, slot.mirror);
    assert_eq!(placed[0].pitch, Some(FISHING_PITCH));
    let next = FISHING
        .iter()
        .find(|s| s.y == slot.y && s.x != slot.x && (s.x < CX) == (slot.x < CX));
    assert_eq!(next.map(|n| (n.x - slot.x).abs()), Some(fx(FISHING_PITCH)));
}

#[test]
fn a_ship_at_a_dock_the_anchorage_or_the_fishing_grounds_has_a_label_pitch_and_a_blocked_one_none()
{
    let at = |a: Activity| one(a).pitch;
    assert_eq!(at(Activity::Done { since_ms: 1 }), Some(PITCH));
    assert_eq!(at(Activity::Anchored { since_ms: 1 }), Some(PITCH));
    assert_eq!(at(blocked(1)), None, "the wooden docks have a berth a side");
    assert_eq!(at(Activity::Working), Some(FISHING_PITCH));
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
    busy.tokens_per_min = 5_700;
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
            (slot.x, slot.y),
            "the slot's own y, which the spread moved"
        );
    }
    harbour.resize(&View::new(1));
    let back = ship_draws(&v, &mut harbour, SETTLED + 600).placed;
    assert_eq!(harbour.motion.underway(), 0);
    assert_eq!(back, small);
}

#[test]
fn a_selected_hidden_ship_is_placed_at_once_for_the_one_that_stands_down_and_back() {
    let ships: Vec<Session> = (0..3)
        .map(|i| session(&format!("w{i}"), Activity::Working))
        .collect();
    let mut shown = view(ships);
    shown.hidden.insert("w1".to_owned());
    let mut harbour = Harbour::default();
    ship_draws(&shown, &mut harbour, 0);
    ship_draws(&shown, &mut harbour, SETTLED);
    let seated = |harbour: &mut Harbour, t_ms| {
        let found = ship_draws(&shown, harbour, t_ms);
        assert_eq!(found.ghosts.len(), 0, "nobody sails off");
        assert_eq!(harbour.motion.underway(), 0, "nobody sails in");
        assert!(found.placed.iter().all(|p| (p.draw.x, p.draw.y) == p.berth));
        found.placed.iter().map(|p| p.ship_idx).collect::<Vec<_>>()
    };
    assert_eq!(seated(&mut harbour, SETTLED + 200), [0, 2]);
    harbour.select(Some("w1"));
    // Both others work and neither has a turn's start, so the first of the zone stands down.
    assert_eq!(seated(&mut harbour, SETTLED + 400), [1, 2]);
    assert_eq!(seated(&mut harbour, SETTLED + 600), [1, 2]);
    harbour.select(Some("w2"));
    assert_eq!(seated(&mut harbour, SETTLED + 800), [0, 2]);
    harbour.select(None);
    assert_eq!(seated(&mut harbour, SETTLED + 1_000), [0, 2]);
}
