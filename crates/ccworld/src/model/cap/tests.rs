use std::collections::BTreeSet;

use super::*;
use crate::model::types::BlockReason;

fn ship(id: &str, activity: Activity) -> Session {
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

fn blocked(id: &str, since_ms: u64) -> Session {
    let reason = BlockReason::Question;
    ship(id, Activity::Blocked { reason, since_ms })
}

fn error(id: &str, since_ms: u64) -> Session {
    let message = "x".to_string();
    ship(id, Activity::Error { message, since_ms })
}

fn working(id: &str, turn_started_ms: u64) -> Session {
    Session {
        turn_started_ms: Some(turn_started_ms),
        ..ship(id, Activity::Working)
    }
}

fn done(id: &str, since_ms: u64) -> Session {
    ship(id, Activity::Done { since_ms })
}

fn anchored(id: &str, since_ms: u64) -> Session {
    ship(id, Activity::Anchored { since_ms })
}

fn limited(id: &str, since_ms: u64) -> Session {
    let (resets_at_s, since_ms) = (9, since_ms);
    ship(
        id,
        Activity::Limited {
            resets_at_s,
            since_ms,
        },
    )
}

fn set(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|s| (*s).to_string()).collect()
}

fn numbered(prefix: &str, n: u64, make: fn(&str, u64) -> Session) -> Vec<Session> {
    (0..n)
        .map(|i| make(&format!("{prefix}{i:02}"), 100 + i))
        .collect()
}

#[test]
fn twelve_ships_or_fewer_hide_nothing() {
    assert_eq!(hidden_ids(&[]), set(&[]));
    assert_eq!(hidden_ids(&numbered("a", 12, anchored)), set(&[]));
    assert_eq!(hidden_ids(&numbered("b", 12, blocked)), set(&[]));
}

#[test]
fn eight_blocked_and_twelve_working_draw_twelve_and_hide_eight_working() {
    let mut ships = numbered("b", 8, blocked);
    ships.extend(numbered("w", 12, working));
    let hidden = hidden_ids(&ships);
    assert_eq!(hidden.len(), 8);
    assert!(hidden.iter().all(|id| id.starts_with('w')), "{hidden:?}");
    // The four working ships kept are the ones whose turns began last.
    assert_eq!(
        hidden,
        set(&["w00", "w01", "w02", "w03", "w04", "w05", "w06", "w07"])
    );
}

#[test]
fn thirteen_blocked_draw_twelve_and_hide_the_one_blocked_longest() {
    let ships = numbered("b", 13, blocked);
    assert_eq!(hidden_ids(&ships), set(&["b00"]));
}

#[test]
fn blocked_beats_working() {
    let mut ships = numbered("w", 12, working);
    ships.push(blocked("late", 10_000));
    assert_eq!(hidden_ids(&ships), set(&["w00"]));
}

#[test]
fn error_beats_working() {
    let mut ships = numbered("w", 12, working);
    ships.push(error("err", 1));
    assert_eq!(hidden_ids(&ships), set(&["w00"]));
}

#[test]
fn blocked_and_error_share_a_group_ranked_by_idle_time() {
    let mut ships = numbered("b", 11, blocked);
    ships.push(error("err", 50));
    ships.push(blocked("fresh", 5_000));
    // `err` has waited since 50, longer than every blocked ship, so it goes first.
    assert_eq!(hidden_ids(&ships), set(&["err"]));
}

#[test]
fn the_groups_are_dropped_anchored_then_done_then_working_then_blocked() {
    let mut ships = numbered("b", 4, blocked);
    ships.extend(numbered("w", 4, working));
    ships.extend(numbered("d", 4, done));
    ships.extend(numbered("a", 2, anchored));
    ships.push(limited("l", 1));
    ships.extend(numbered("e", 2, error));
    // Seventeen ships: five go. Limited and the two anchored are the three last kept; then
    // the longest-idle two Done.
    assert_eq!(hidden_ids(&ships), set(&["l", "a00", "a01", "d00", "d01"]));
    ships.extend(numbered("x", 5, blocked));
    // Eleven blocked or errored ships come first; one working ship, the newest turn, fills
    // the twelve.
    assert_eq!(
        hidden_ids(&ships),
        set(&[
            "l", "a00", "a01", "d00", "d01", "d02", "d03", "w00", "w01", "w02"
        ])
    );
}

#[test]
fn anchored_and_limited_are_one_group_ranked_by_idle_time() {
    for (anchored_at, gone) in [(300, "lim"), (100, "anc")] {
        let mut ships = numbered("w", 11, working);
        ships.push(limited("lim", 200));
        ships.push(anchored("anc", anchored_at));
        assert_eq!(
            hidden_ids(&ships),
            set(&[gone]),
            "anchored at {anchored_at}"
        );
    }
}

#[test]
fn the_longest_idle_goes_first_within_a_group() {
    let mut ships = vec![done("new", 900), done("old", 100), done("mid", 500)];
    ships.extend(numbered("w", 11, working));
    assert_eq!(hidden_ids(&ships), set(&["old", "mid"]));
    ships.push(anchored("a", 1));
    assert_eq!(hidden_ids(&ships), set(&["a", "old", "mid"]));
}

#[test]
fn a_tie_drops_the_ship_earlier_in_the_list() {
    let mut ships: Vec<Session> = ["m0", "k0", "z0", "a0", "m1", "k1", "z1", "a1"]
        .iter()
        .map(|id| anchored(id, 7))
        .collect();
    ships.extend(numbered("w", 5, working));
    // Thirteen ships, eight tied: the ids say nothing, the position does.
    assert_eq!(hidden_ids(&ships), set(&["m0"]));
    ships.push(anchored("n", 7));
    assert_eq!(hidden_ids(&ships), set(&["m0", "k0"]));
}

#[test]
fn a_working_ship_with_no_turn_start_goes_before_one_with_a_start() {
    let mut ships = numbered("w", 12, working);
    ships.push(ship("none", Activity::Working));
    assert_eq!(hidden_ids(&ships), set(&["none"]));
}

#[test]
fn a_cut_off_ship_is_drawn_before_an_idle_one_and_after_a_done_one() {
    let cut_off = |id: &str, since_ms| ship(id, Activity::CutOff { since_ms });
    let mut ships = numbered("w", 11, working);
    ships.extend([anchored("idle", 500), cut_off("cut", 1)]);
    assert_eq!(hidden_ids(&ships), set(&["idle"]));
    let mut ships = numbered("w", 11, working);
    ships.extend([done("done", 500), cut_off("cut", 1)]);
    assert_eq!(hidden_ids(&ships), set(&["cut"]));
}

#[test]
fn an_ended_turn_ranks_as_working_done_or_resting() {
    let rank = |agents, seen| {
        keep_rank(&Activity::Background {
            since_ms: 1,
            agents,
            tasks: 1,
            seen,
        })
    };
    assert_eq!(rank(1, false), keep_rank(&Activity::Working));
    assert_eq!(rank(0, false), keep_rank(&Activity::Done { since_ms: 1 }));
    assert_eq!(
        rank(0, true),
        keep_rank(&Activity::Anchored { since_ms: 1 })
    );
}

#[test]
fn a_selected_hidden_ship_takes_the_place_of_the_least_important_of_its_zone() {
    let mut ships: Vec<Session> = (0..10).map(|i| working(&format!("w{i}"), i)).collect();
    ships.extend([anchored("a1", 5), anchored("a2", 9)]);
    ships.extend([anchored("a3", 1), done("d", 2)]);
    let hidden = hidden_ids(&ships);
    assert_eq!(hidden.iter().collect::<Vec<_>>(), ["a1", "a3"]);
    // Done and anchored lie in one zone: the longest anchored of those drawn stands down.
    assert_eq!(stand_down(&ships, &hidden, "a3"), Some("a2"));
    // A drawn ship needs nobody to stand down, and neither does one that is gone.
    assert_eq!(stand_down(&ships, &hidden, "w0"), None);
    assert_eq!(stand_down(&ships, &hidden, "no such ship"), None);
}

#[test]
fn a_zone_with_no_ship_drawn_takes_the_least_important_of_all() {
    let mut ships: Vec<Session> = (0..12)
        .map(|i| blocked(&format!("b{i}"), 100 + i))
        .collect();
    ships.push(done("d", 1));
    let hidden = hidden_ids(&ships);
    assert_eq!(hidden.iter().collect::<Vec<_>>(), ["d"]);
    assert_eq!(stand_down(&ships, &hidden, "d"), Some("b0"));
}
