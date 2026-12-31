//! Tests for slack sails: which ships get them, and that nothing else about a ship changes.

use super::*;
use crate::model::types::QUIET_AFTER_MS;

const NOW: u64 = 1_700_006_400_000;
/// The first millisecond at which a session of `last_sign` is quiet.
const TURNS: u64 = NOW + QUIET_AFTER_MS;

/// A session in `activity` that showed its last sign of life at `NOW`.
fn last_sign(id: &str, activity: Activity) -> Session {
    Session {
        sign_ms: Some(NOW),
        ..session(id, activity)
    }
}

/// The ships of `v` at `t_ms` on the animation clock and `now_ms` on the wall's.
fn at(v: &FleetView, harbour: &mut Harbour, t_ms: u64, now_ms: u64) -> Vec<Placed> {
    let mut placed = ship_draws(v, harbour, t_ms).placed;
    slacken(&mut placed, v, now_ms);
    placed
}

#[test]
fn a_working_ship_goes_slack_when_the_session_turns_quiet_and_full_with_the_next_sign() {
    let mut v = view(vec![last_sign("a", Activity::Working)]);
    let mut harbour = Harbour::default();
    at(&v, &mut harbour, 0, NOW);
    let before = at(&v, &mut harbour, SETTLED, TURNS - 1);
    assert_eq!(summary(&before[0]), (Sails::Set, None, None, true, false));
    let quiet = at(&v, &mut harbour, SETTLED, TURNS);
    assert_eq!(summary(&quiet[0]), (Sails::Slack, None, None, false, false));
    // Only the sails and the wake differ.
    let mut same = quiet.clone();
    same[0].draw.look.sails = Sails::Set;
    same[0].draw.wake = true;
    assert_eq!(same, before);

    v.ships[0].sign_ms = Some(TURNS + 200);
    let after = at(&v, &mut harbour, SETTLED, TURNS + 200);
    assert_eq!(after, before);
}

#[test]
fn only_the_quiet_ship_of_a_fleet_goes_slack() {
    let since_ms = NOW;
    let background = |agents, seen| Activity::Background {
        agents,
        tasks: 1,
        since_ms,
        seen,
    };
    let failed = Activity::Error {
        message: "x".into(),
        since_ms,
    };
    let limited = Activity::Limited {
        resets_at_s: 9,
        since_ms,
    };
    let mut busy = last_sign("busy", Activity::Working);
    busy.sign_ms = Some(TURNS);
    let v = view(vec![
        busy,
        last_sign("asks", blocked(since_ms)),
        last_sign("done", Activity::Done { since_ms }),
        last_sign("rests", Activity::Anchored { since_ms }),
        last_sign("cut", Activity::CutOff { since_ms }),
        last_sign("limit", limited),
        last_sign("burns", failed),
        last_sign("agents", background(1, true)),
        last_sign("tasks", background(0, false)),
        last_sign("quiet", Activity::Working),
    ]);
    let mut harbour = Harbour::default();
    let plain = ship_draws(&v, &mut harbour, SETTLED).placed;
    let mut slackened = plain.clone();
    slacken(&mut slackened, &v, 2 * TURNS);
    slackened.retain(|p| p.draw.look.sails == Sails::Slack);
    assert_eq!(slackened.len(), 2, "both working ships, long after");

    let mut slackened = plain.clone();
    slacken(&mut slackened, &v, TURNS);
    let changed: Vec<&str> = plain
        .iter()
        .zip(&slackened)
        .filter(|(a, b)| a != b)
        .map(|(a, _)| v.ships[a.ship_idx].id.as_str())
        .collect();
    assert_eq!(changed, ["quiet"]);
}

#[test]
fn a_ship_that_turns_quiet_under_way_sails_on_along_its_way_without_a_wake() {
    let ended = view(vec![last_sign("a", Activity::Done { since_ms: NOW })]);
    let working = view(vec![last_sign("a", Activity::Working)]);
    let mut harbour = Harbour::default();
    at(&ended, &mut harbour, 0, NOW);
    at(&ended, &mut harbour, SETTLED, NOW);
    let mut twin = Harbour::default();
    at(&ended, &mut twin, 0, NOW);
    at(&ended, &mut twin, SETTLED, NOW);
    let mut under_way = 0;
    for tick in 1..=30 {
        let t_ms = SETTLED + 200 * tick;
        let now_ms = TURNS - 1_000 + 200 * tick;
        let quiet = &at(&working, &mut harbour, t_ms, now_ms)[0].draw;
        let busy = &at(&working, &mut twin, t_ms, NOW)[0].draw;
        assert_eq!(
            (quiet.x, quiet.y, quiet.mirror),
            (busy.x, busy.y, busy.mirror)
        );
        let slack = tick >= 5;
        assert_eq!(quiet.look.sails == Sails::Slack, slack, "tick {tick}");
        assert_eq!(quiet.wake, !slack, "tick {tick}");
        under_way += usize::from(slack && quiet.fx.underway);
    }
    assert!(under_way > 3, "quiet for {under_way} ticks of the voyage");
}

#[test]
fn the_ship_of_a_quiet_session_that_ends_sails_off_with_full_sails_and_a_wake() {
    let v = view(vec![last_sign("a", Activity::Working)]);
    let mut harbour = Harbour::default();
    at(&v, &mut harbour, 0, TURNS);
    at(&v, &mut harbour, SETTLED, TURNS);
    let ghosts = ship_draws(&view(Vec::new()), &mut harbour, SETTLED + 200).ghosts;
    assert_eq!((ghosts[0].look.sails, ghosts[0].wake), (Sails::Set, true));
}
