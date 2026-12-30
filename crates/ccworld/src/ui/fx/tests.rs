use super::*;
use crate::model::types::{BlockReason, Compaction, Context, PlanLimit};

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

fn error(since_ms: u64) -> Activity {
    Activity::Error {
        message: "x".into(),
        since_ms,
    }
}

fn limited(since_ms: u64) -> Activity {
    Activity::Limited {
        resets_at_s: 9,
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

/// `clock`'s record for the first ship of `v` at `t_ms`.
fn fx_of(clock: &FxClock, v: &FleetView, t_ms: u64) -> ShipFx {
    clock.ship_fx(&v.ships[0], v, t_ms)
}

/// Observes `v` at `t_ms`, then reads the record of its ship `id`.
fn step(clock: &mut FxClock, v: &FleetView, t_ms: u64, id: &str) -> ShipFx {
    clock.observe(v, t_ms);
    let s = v.ships.iter().find(|s| s.id == id);
    s.map_or_else(ShipFx::default, |s| clock.ship_fx(s, v, t_ms))
}

/// A record with only `error_ms` set, as a quiet ship with no context has it.
fn burning(error_ms: u64) -> ShipFx {
    ShipFx {
        error_ms: Some(error_ms),
        pre_lit: 256,
        ..ShipFx::default()
    }
}

#[test]
fn catch_levels_follow_the_thresholds() {
    // Per minute: 30 and 90 tokens a second.
    assert_eq!((CATCH_STEADY, CATCH_HEAVY), (1_800, 5_400));
    let levels: Vec<u8> = [0, 59, 60, 1_799, 1_800, 5_399, 5_400, u32::MAX]
        .into_iter()
        .map(catch_level)
        .collect();
    assert_eq!(levels, [0, 0, 1, 1, 2, 2, 3, 3]);
}

#[test]
fn only_a_limited_ship_is_frozen_even_while_the_plan_limit_holds() {
    let mut v = view(Vec::new());
    let states = [
        (limited(1), true),
        (Activity::Working, false),
        (Activity::Done { since_ms: 1 }, false),
        (Activity::Anchored { since_ms: 1 }, false),
        (error(1), false),
        (
            Activity::Blocked {
                reason: BlockReason::Question,
                since_ms: 1,
            },
            false,
        ),
    ];
    for limit in [false, true] {
        v.plan_limit = limit.then(|| PlanLimit {
            window: "five_hour".into(),
            resets_at_s: 9,
            hit_ms: 0,
        });
        for (activity, want) in &states {
            let s = session("a", activity.clone());
            assert_eq!(frozen(&s, &v), *want, "{activity:?} limit {limit}");
        }
    }
}

#[test]
fn an_error_there_at_the_first_look_is_old_and_stays_old() {
    let mut clock = FxClock::new();
    let v = view(vec![session("a", error(10))]);
    assert_eq!(step(&mut clock, &v, 0, "a"), burning(OLD_MS));
    assert_eq!(step(&mut clock, &v, 7_000, "a"), burning(OLD_MS));
}

#[test]
fn an_error_after_the_first_look_counts_from_when_it_was_seen() {
    let mut clock = FxClock::new();
    let a = session("a", error(10));
    clock.observe(&view(vec![a.clone(), session("b", Activity::Working)]), 0);
    let v = view(vec![a, session("b", error(4_000))]);
    assert_eq!(step(&mut clock, &v, 5_000, "b"), burning(0));
    assert_eq!(step(&mut clock, &v, 6_200, "b"), burning(1_200));
    assert_eq!(step(&mut clock, &v, 6_200, "a"), burning(OLD_MS));
}

#[test]
fn a_session_that_arrives_burning_after_the_start_flares() {
    let mut clock = FxClock::new();
    clock.observe(&view(Vec::new()), 0);
    let v = view(vec![session("a", error(1))]);
    assert_eq!(step(&mut clock, &v, 3_000, "a"), burning(0));
}

#[test]
fn a_second_error_restarts_and_recovery_ends_the_burn() {
    let mut clock = FxClock::new();
    clock.observe(&view(Vec::new()), 0);
    step(&mut clock, &view(vec![session("a", error(1))]), 1_000, "a");
    let again = view(vec![session("a", error(2))]);
    assert_eq!(step(&mut clock, &again, 4_000, "a"), burning(0));
    assert_eq!(step(&mut clock, &again, 4_500, "a"), burning(500));
    let calm = view(vec![session("a", Activity::Working)]);
    assert_eq!(step(&mut clock, &calm, 5_000, "a").error_ms, None);
}

#[test]
fn an_error_never_observed_reads_as_old() {
    let mut clock = FxClock::new();
    clock.observe(&view(vec![session("a", error(1))]), 0);
    clock.observe(&view(vec![session("a", Activity::Working)]), 1_000);
    let unseen = view(vec![session("a", error(2)), session("z", error(3))]);
    assert_eq!(fx_of(&clock, &unseen, 2_000), burning(OLD_MS));
    assert_eq!(
        clock.ship_fx(&unseen.ships[1], &unseen, 2_000),
        burning(OLD_MS)
    );
}

#[test]
fn a_freeze_counts_from_when_it_was_seen_and_ends_after_the_reset() {
    let mut clock = FxClock::new();
    clock.observe(&view(Vec::new()), 0);
    let v = view(vec![session("a", limited(1_500))]);
    assert_eq!(step(&mut clock, &v, 2_000, "a").frozen_ms, Some(0));
    assert_eq!(step(&mut clock, &v, 2_800, "a").frozen_ms, Some(800));
    let anchored = view(vec![session("a", Activity::Anchored { since_ms: 9 })]);
    assert_eq!(step(&mut clock, &anchored, 3_000, "a").frozen_ms, None);
}

#[test]
fn a_new_limit_while_still_limited_restarts_the_freeze() {
    let mut clock = FxClock::new();
    clock.observe(&view(Vec::new()), 0);
    let first = view(vec![session("a", limited(1_500))]);
    step(&mut clock, &first, 2_000, "a");
    assert_eq!(step(&mut clock, &first, 2_800, "a").frozen_ms, Some(800));
    let second = view(vec![session("a", limited(2_900))]);
    assert_eq!(step(&mut clock, &second, 3_000, "a").frozen_ms, Some(0));
    assert_eq!(step(&mut clock, &second, 3_400, "a").frozen_ms, Some(400));
}

#[test]
fn a_freeze_there_at_the_first_look_is_old() {
    let mut clock = FxClock::new();
    let v = view(vec![session("a", limited(1))]);
    let fx = step(&mut clock, &v, 0, "a");
    assert_eq!((fx.frozen_ms, fx.error_ms), (Some(OLD_MS), None));
    assert_eq!(step(&mut clock, &v, 9_000, "a").frozen_ms, Some(OLD_MS));
}

fn compacted(at_ms: u64) -> Session {
    let mut s = session("a", Activity::Working);
    s.compaction = Some(Compaction {
        at_ms,
        pre_tokens: None,
    });
    s
}

#[test]
fn a_new_compaction_counts_from_when_it_was_seen() {
    let mut clock = FxClock::new();
    clock.observe(&view(vec![session("a", Activity::Working)]), 0);
    let v = view(vec![compacted(77)]);
    assert_eq!(step(&mut clock, &v, 3_000, "a").compacted_ms, Some(0));
    assert_eq!(step(&mut clock, &v, 5_000, "a").compacted_ms, Some(2_000));
    let next = view(vec![compacted(99)]);
    assert_eq!(step(&mut clock, &next, 6_000, "a").compacted_ms, Some(0));
    let none = view(vec![session("a", Activity::Working)]);
    assert_eq!(step(&mut clock, &none, 7_000, "a").compacted_ms, None);
}

#[test]
fn a_compaction_there_at_the_first_look_plays_no_sweep() {
    let mut clock = FxClock::new();
    let v = view(vec![compacted(77)]);
    assert_eq!(step(&mut clock, &v, 0, "a").compacted_ms, None);
    assert_eq!(step(&mut clock, &v, 4_000, "a").compacted_ms, None);
}

#[test]
fn pre_lit_is_the_share_of_the_point_before_the_compaction() {
    let lit = |pre: Option<u64>, point: Option<u64>| {
        let mut s = session("a", Activity::Working);
        s.compaction = Some(Compaction {
            at_ms: 1,
            pre_tokens: pre,
        });
        s.context = Some(Context {
            used_tokens: 1,
            point_tokens: point,
        });
        FxClock::new().ship_fx(&s, &view(Vec::new()), 0).pre_lit
    };
    assert_eq!(lit(Some(50_000), Some(100_000)), 128);
    assert_eq!(lit(Some(0), Some(100_000)), 0);
    assert_eq!(lit(Some(99_999), Some(100_000)), 255);
    assert_eq!(lit(Some(300_000), Some(100_000)), 256);
    assert_eq!(lit(Some(u64::MAX), Some(1)), 256);
    assert_eq!(lit(None, Some(100_000)), 256);
    assert_eq!(lit(Some(50_000), None), 256);
    assert_eq!(lit(Some(50_000), Some(0)), 256);
}

#[test]
fn pre_lit_is_unknown_without_a_context_or_a_compaction() {
    let mut s = session("a", Activity::Working);
    s.compaction = Some(Compaction {
        at_ms: 1,
        pre_tokens: Some(10),
    });
    let v = view(Vec::new());
    assert_eq!(FxClock::new().ship_fx(&s, &v, 0).pre_lit, 256);
    s.compaction = None;
    s.context = Some(Context {
        used_tokens: 10,
        point_tokens: Some(20),
    });
    assert_eq!(FxClock::new().ship_fx(&s, &v, 0).pre_lit, 256);
}

#[test]
fn catch_and_subagents_copy_the_session() {
    let mut s = session("a", Activity::Working);
    s.tokens_per_min = 2_700;
    s.subagents = 17;
    let v = view(vec![s]);
    let mut clock = FxClock::new();
    assert_eq!(
        step(&mut clock, &v, 0, "a"),
        ShipFx {
            catch: 2,
            subagents: 17,
            pre_lit: 256,
            ..ShipFx::default()
        }
    );
}

#[test]
fn a_session_gone_from_the_view_is_forgotten() {
    let mut clock = FxClock::default();
    assert_eq!((clock.len(), clock.is_empty()), (0, true));
    let both = view(vec![
        session("a", error(1)),
        session("b", Activity::Working),
    ]);
    clock.observe(&both, 0);
    assert_eq!((clock.len(), clock.is_empty()), (2, false));
    clock.observe(&view(vec![session("b", Activity::Working)]), 1_000);
    assert_eq!(clock.len(), 1);
    // Back after a gap it is a new arrival, so its error flares.
    let back = view(vec![session("a", error(1))]);
    assert_eq!(step(&mut clock, &back, 2_000, "a"), burning(0));
    assert_eq!(clock.len(), 1);
}
