//! Tests for the title's words.

use super::*;
use crate::bench::synthetic_fleet;
use crate::model::types::{BlockReason, Session};

fn ship(name: &str, activity: Activity) -> Session {
    let base = synthetic_fleet(1_700_000_000_000).ships[0].clone();
    Session {
        id: name.to_owned(),
        name: name.to_owned(),
        activity,
        ..base
    }
}

fn blocked(since_ms: u64) -> Activity {
    Activity::Blocked {
        reason: BlockReason::Question,
        since_ms,
    }
}

fn failed(since_ms: u64) -> Activity {
    Activity::Error {
        message: "x".to_owned(),
        since_ms,
    }
}

fn view(ships: Vec<Session>) -> FleetView {
    FleetView {
        ships,
        ..FleetView::default()
    }
}

#[test]
fn only_blocked_and_failed_sessions_are_named_longest_waiting_first() {
    let quiet = view(vec![
        ship("w", Activity::Working),
        ship("d", Activity::Done { since_ms: 1 }),
        ship("a", Activity::Anchored { since_ms: 1 }),
    ]);
    assert_eq!(title(&quiet), "ccworld");
    assert_eq!(title(&view(Vec::new())), "ccworld");
    let v = view(vec![
        ship("web", failed(1)),
        ship("d", Activity::Done { since_ms: 1 }),
        ship("api", blocked(9)),
    ]);
    assert_eq!(title(&v), "2 need you: api, web");
    assert_eq!(
        title(&view(vec![ship("api", blocked(1))])),
        "1 needs you: api"
    );
}

#[test]
fn the_keeper_counts_as_one_that_waits() {
    let mut v = view(vec![ship("api", blocked(9))]);
    v.keeper = Some(ship("k", blocked(1)));
    assert_eq!(title(&v), "2 need you: keeper, api");
}

#[test]
fn names_are_stripped_of_control_and_reordering_chars_and_cut() {
    let hostile = "a\x1b]0;x\x07b\n\u{202e}c\u{2066}d\u{9b}";
    assert_eq!(shown(hostile), "a]0;xbcd");
    assert_eq!(shown("\x1b\x07 "), "unnamed");
    assert_eq!(shown(&"x".repeat(20)), "x".repeat(20));
    assert_eq!(
        shown(&"é".repeat(21)),
        format!("{}\u{2026}", "é".repeat(19))
    );
}

#[test]
fn sessions_whose_names_do_not_fit_are_counted() {
    let ships = |n: u64| {
        view(
            (0..n)
                .map(|i| ship(&format!("session-number-{i:02}"), blocked(i)))
                .collect(),
        )
    };
    assert_eq!(
        title(&ships(5)),
        "5 need you: session-number-00, session-number-01, session-number-02, +2"
    );
    let three = title(&ships(3));
    assert!(!three.contains('+'), "{three}");
}
