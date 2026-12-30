//! Tests for notice decisions.

use super::*;
use crate::model::types::{Activity, Session};

fn session(id: &str, pid: u32) -> Session {
    Session {
        id: id.to_string(),
        pid,
        cwd: "/w".into(),
        name: id.to_string(),
        activity: Activity::Working,
        model: None,
        branch: None,
        context: None,
        tokens_per_min: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: None,
        usage_share_pct: None,
        hooks_seen: false,
        compaction: None,
        cache: None,
        sign_ms: None,
    }
}

fn view(ids: &[(&str, u32)]) -> FleetView {
    FleetView {
        ships: ids.iter().map(|(i, p)| session(i, *p)).collect(),
        ..FleetView::default()
    }
}

fn blocked(id: &str, since_ms: u64) -> Transition {
    Transition::Blocked {
        id: id.to_string(),
        reason: BlockReason::Question,
        since_ms,
    }
}

fn limit(resets: u64, since_ms: u64) -> Transition {
    Transition::PlanLimitHit {
        limit: PlanLimit {
            window: "five_hour".into(),
            resets_at_s: resets,
            hit_ms: since_ms,
        },
        since_ms,
    }
}

#[test]
fn blocked_once_then_new_block_gets_next_id() {
    let mut n = Notifier::new(100);
    let v = view(&[("a", 7)]);
    let out = n.decide(&[blocked("a", 200)], &v);
    assert_eq!(
        out,
        vec![Notice {
            id: "ccw-100-1".into(),
            kind: NoticeKind::Blocked(BlockReason::Question),
            session_id: Some("a".into()),
            pid: Some(7),
            since_ms: 200,
        }]
    );
    assert_eq!(n.decide(&[blocked("a", 200)], &v).len(), 0);
    let out = n.decide(&[blocked("a", 300)], &v);
    assert_eq!(out[0].id, "ccw-100-2");
}

#[test]
fn a_waiting_block_notifies_like_any_other() {
    let mut n = Notifier::new(100);
    let t = Transition::Blocked {
        id: "a".into(),
        reason: BlockReason::Waiting,
        since_ms: 200,
    };
    let out = n.decide(&[t], &view(&[("a", 7)]));
    assert_eq!(out[0].kind, NoticeKind::Blocked(BlockReason::Waiting));
    assert_eq!(out[0].pid, Some(7));
}

#[test]
fn replay_before_start_is_dropped_for_good() {
    let mut n = Notifier::new(100);
    let v = view(&[("a", 7)]);
    assert_eq!(n.decide(&[blocked("a", 99)], &v).len(), 0);
    assert_eq!(n.decide(&[blocked("a", 99)], &v).len(), 0);
    assert_eq!(n.decide(&[blocked("a", 100)], &v).len(), 1);
}

#[test]
fn errored_once() {
    let mut n = Notifier::new(0);
    let v = view(&[("a", 7)]);
    let t = Transition::Errored {
        id: "a".into(),
        message: "boom".into(),
        since_ms: 5,
    };
    let out = n.decide(std::slice::from_ref(&t), &v);
    assert_eq!(out[0].kind, NoticeKind::Errored("boom".into()));
    assert_eq!(n.decide(&[t], &v).len(), 0);
}

#[test]
fn error_and_block_with_same_time_are_distinct() {
    let mut n = Notifier::new(0);
    let v = view(&[("a", 7)]);
    let e = Transition::Errored {
        id: "a".into(),
        message: "x".into(),
        since_ms: 5,
    };
    assert_eq!(n.decide(&[blocked("a", 5), e], &v).len(), 2);
}

#[test]
fn plan_limit_once_per_reset_time() {
    let mut n = Notifier::new(0);
    let v = view(&[]);
    let out = n.decide(&[limit(1000, 1), limit(1000, 2)], &v);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].session_id, None);
    assert_eq!(out[0].pid, None);
    assert_eq!(n.decide(&[limit(2000, 3)], &v).len(), 1);
}

#[test]
fn unknown_session_is_dropped() {
    let mut n = Notifier::new(0);
    assert_eq!(n.decide(&[blocked("zz", 5)], &view(&[("a", 1)])).len(), 0);
    assert_eq!(n.keys_len(), 0);
}

#[test]
fn errored_for_unknown_session_is_dropped() {
    let mut n = Notifier::new(0);
    let t = Transition::Errored {
        id: "zz".into(),
        message: "boom".into(),
        since_ms: 5,
    };
    assert_eq!(n.decide(&[t], &view(&[("a", 1)])).len(), 0);
    assert_eq!(n.keys_len(), 0);
}

#[test]
fn targets_resolve_and_are_bounded() {
    let mut n = Notifier::new(0);
    let v = view(&[("a", 7)]);
    for i in 0..65 {
        n.decide(&[blocked("a", i + 1)], &v);
    }
    assert_eq!(n.target("ccw-0-1"), None);
    assert_eq!(n.target("ccw-0-2"), Some(("a".to_string(), 7)));
    assert_eq!(n.target("ccw-0-65"), Some(("a".to_string(), 7)));
    assert_eq!(n.target("nope"), None);
}

#[test]
fn prune_caps_dead_keys_and_keeps_live() {
    let mut n = Notifier::new(0);
    let v = view(&[("live", 1), ("dead", 2)]);
    n.decide(&[blocked("live", 1)], &v);
    let dead: Vec<Transition> = (1..=257).map(|i| blocked("dead", i)).collect();
    n.decide(&dead, &v);
    assert_eq!(n.keys_len(), 258);
    n.prune(&["live".to_string()]);
    assert_eq!(n.keys_len(), 257);
    assert_eq!(n.decide(&[blocked("live", 1)], &v).len(), 0);
    assert_eq!(n.decide(&[blocked("dead", 1)], &v).len(), 1);
    assert_eq!(n.decide(&[blocked("dead", 2)], &v).len(), 0);
}

#[test]
fn prune_keeps_the_newest_key_of_each_live_session_apart() {
    let mut n = Notifier::new(0);
    let v = view(&[("a", 1), ("b", 2)]);
    let sent = [
        blocked("a", 1),
        blocked("b", 1),
        blocked("a", 2),
        blocked("b", 2),
    ];
    n.decide(&sent, &v);
    n.prune(&["a".to_string(), "b".to_string()]);
    assert_eq!(n.keys_len(), 2 * KEEP_LIVE_KEYS);
    assert_eq!(n.decide(&[blocked("a", 2), blocked("b", 2)], &v).len(), 0);
    assert_eq!(n.decide(&[blocked("a", 1)], &v).len(), 1);
}

#[test]
fn prune_bounds_a_live_sessions_keys_to_its_newest() {
    let mut n = Notifier::new(0);
    let v = view(&[("live", 1)]);
    let ts: Vec<Transition> = (1..=300).map(|i| blocked("live", i)).collect();
    n.decide(&ts, &v);
    n.prune(&["live".to_string()]);
    assert_eq!(n.keys_len(), KEEP_LIVE_KEYS);
    // The newest key survives, so a repeat of it is still not sent.
    assert_eq!(n.decide(&[blocked("live", 300)], &v).len(), 0);
    assert_eq!(n.decide(&[blocked("live", 301)], &v).len(), 1);
    n.prune(&[]);
    assert_eq!(n.keys_len(), KEEP_LIVE_KEYS + 1);
}

#[test]
fn prune_counts_plan_keys_as_dead_and_handles_colon_ids() {
    let mut n = Notifier::new(0);
    let v = view(&[("a:b", 1)]);
    n.decide(&[blocked("a:b", 1), limit(5, 1)], &v);
    n.prune(&["a:b".to_string()]);
    assert_eq!(n.keys_len(), 2);
}

#[test]
fn notice_ids_differ_between_runs_started_at_different_times() {
    let v = view(&[("a", 7)]);
    let first = Notifier::new(100).decide(&[blocked("a", 200)], &v);
    let second = Notifier::new(150).decide(&[blocked("a", 200)], &v);
    assert_ne!(first[0].id, second[0].id);
}
