//! A busy status stamped after a turn end is a new turn, whenever the poll reads it.

use super::{file, run, status, step, transitions};
use crate::model::machine::Tracker;
use crate::model::types::{Activity, Transition};

#[test]
fn no_hooks_a_busy_change_after_the_turn_end_is_working() {
    for polls in [
        // The turn end and the next turn's busy status are read in the same poll.
        &[
            "1000 busy 500",
            "3000 busy 2000 | | end=1500",
            "4000 busy 2000",
        ][..],
        // The busy status is read a poll before the turn end it follows.
        &[
            "1000 busy 500",
            "2500 busy 2000",
            "3000 busy 2000 | | end=1500",
            "4000 busy 2000",
        ][..],
    ] {
        let (t, _) = run("busy", polls);
        assert_eq!(t.activity(), &Activity::Working, "{polls:?}");
        assert_eq!(t.turn_started_ms(), Some(2000), "{polls:?}");
    }
}

#[test]
fn no_hooks_never_infers_blocked() {
    let heads = ["busy 1500", "idle 1500", "busy -", "idle -", "- -"];
    let facts = [
        "",
        "unblock=1200",
        "end=1200",
        "reply=1200 line=1200",
        "err=1200:server_error line=1200",
        "err=1200:rate_limit line=1200",
        "quota=1200",
    ];
    for start in ["busy", "idle"] {
        for head in heads {
            for f in facts {
                let first = if f.is_empty() {
                    format!("2000 {head}")
                } else {
                    format!("2000 {head} | | {f}")
                };
                let mut t = Tracker::new(&file(status(start), None), 0);
                for p in [
                    first.as_str(),
                    "70000 busy 65000",
                    "71000 idle 70500 | | end=70400",
                ] {
                    let out = step(&mut t, p);
                    let case = format!("{start}: {first} then {p}");
                    assert!(!matches!(t.activity(), Activity::Blocked { .. }), "{case}");
                    assert!(
                        !out.iter()
                            .any(|tr| matches!(tr, Transition::Blocked { .. })),
                        "{case}"
                    );
                }
            }
        }
    }
}

#[test]
fn no_hooks_two_turns_in_a_row_each_end_done() {
    let (t, _) = run(
        "idle",
        &["2000 busy 1500", "4000 idle 3000", "6000 busy 5000"],
    );
    assert_eq!(t.activity(), &Activity::Working);
    assert_eq!(t.turn_started_ms(), Some(5000));
    let (t, out) = run(
        "idle",
        &[
            "2000 busy 1500",
            "4000 idle 3000",
            "6000 busy 5000",
            "8000 busy 5000 | | end=7000",
        ],
    );
    assert_eq!(t.activity(), &Activity::Done { since_ms: 7000 });
    assert_eq!(t.turn_started_ms(), None);
    assert_eq!(out, transitions(""));
}

#[test]
fn no_hooks_idle_at_start_stays_anchored_past_an_old_turn_end() {
    let (t, out) = run(
        "idle",
        &[
            "1000 idle 500 | | end=400",
            "2000 idle 500 | | end=400 line=450",
        ],
    );
    assert_eq!(t.activity(), &Activity::Anchored { since_ms: 0 });
    assert_eq!(t.turn_started_ms(), None);
    assert_eq!(out, transitions(""));
}
