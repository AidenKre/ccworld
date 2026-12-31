//! A plan limit that has already lifted when it is read, and plan limits that follow one another.

use super::{activity, file, limit, run, status, transitions};
use crate::claude::transcript::{ApiError, QuotaHit, TranscriptFacts};
use crate::model::machine::{Step, Tracker};
use crate::model::types::{Activity, PlanLimit, Transition};

#[test]
fn a_lifted_quota_after_a_rate_limit_stop_failure_anchors_without_an_error() {
    // The StopFailure is read first, the transcript only after the reset at 100 000.
    let (t, out) = run(
        "busy",
        &[
            "1000 busy - | 1000 StopFailure e=rate_limit",
            "100000 idle 1500 | | quota=1000",
        ],
    );
    assert_eq!(t.activity(), &activity("anchored:100000"), "late read");
    assert_eq!(out, transitions(""), "late read: transitions");
    assert_eq!(t.plan_limit(), None, "late read: plan limit");

    // Startup replay: the event and the transcript arrive in one step.
    let (t, out) = run(
        "busy",
        &["200000 idle 1500 | 1000 StopFailure e=rate_limit | quota=1000"],
    );
    assert_eq!(t.activity(), &activity("anchored:200000"), "replay");
    assert_eq!(out, transitions(""), "replay: transitions");
}

/// Transcript facts holding one rejected quota, read at `ts_ms`.
fn quota_hit(ts_ms: u64, window: &str, resets_at_s: u64) -> TranscriptFacts {
    TranscriptFacts {
        api_error: Some(ApiError {
            ts_ms,
            kind: "rate_limit".to_owned(),
            quota: Some(QuotaHit {
                window: window.to_owned(),
                resets_at_s,
                hit_ms: ts_ms,
            }),
        }),
        ..TranscriptFacts::default()
    }
}

fn poll_with(t: &mut Tracker, now_ms: u64, facts: Option<&TranscriptFacts>) -> Vec<Transition> {
    let f = file(status("idle"), Some(1600));
    t.step(&Step {
        now_ms,
        file: &f,
        events: &[],
        transcript: facts,
    })
}

#[test]
fn a_newer_reply_cancels_a_rate_limit_from_stop_failure() {
    let (t, out) = run(
        "busy",
        &[
            "1000 busy - | 1000 StopFailure e=rate_limit",
            "2000 busy - | | reply=1500",
            "61000 busy -",
        ],
    );
    assert_eq!(t.activity(), &Activity::Working);
    assert_eq!(out, transitions(""));
}

#[test]
fn a_new_limit_after_one_lifted_is_reported_and_limits_again() {
    let (mut t, mut out) = run(
        "busy",
        &["2000 idle 1600 | | quota=1500", "100000 idle 1600"],
    );
    assert_eq!(t.activity(), &activity("anchored:100000"));
    out.extend(poll_with(
        &mut t,
        200_000,
        Some(&quota_hit(150_000, "seven_day", 400)),
    ));
    let second = PlanLimit {
        window: "seven_day".to_owned(),
        resets_at_s: 400,
        hit_ms: 150_000,
    };
    assert_eq!(
        out,
        vec![
            Transition::PlanLimitHit {
                limit: limit(),
                since_ms: 1500
            },
            Transition::PlanLimitHit {
                limit: second.clone(),
                since_ms: 150_000
            },
        ]
    );
    assert_eq!(
        t.activity(),
        &Activity::Limited {
            resets_at_s: 400,
            since_ms: 150_000
        }
    );
    assert_eq!(t.plan_limit(), Some(&second));
}

#[test]
fn a_later_limit_while_limited_moves_the_reset() {
    let (mut t, mut out) = run("busy", &["2000 idle 1600 | | quota=1500"]);
    out.extend(poll_with(
        &mut t,
        50_000,
        Some(&quota_hit(40_000, "seven_day", 400)),
    ));
    out.extend(poll_with(&mut t, 100_000, None));
    let weekly = PlanLimit {
        window: "seven_day".to_owned(),
        resets_at_s: 400,
        hit_ms: 40_000,
    };
    assert_eq!(out.len(), 2);
    assert_eq!(
        out[1],
        Transition::PlanLimitHit {
            limit: weekly.clone(),
            since_ms: 40_000
        }
    );
    assert_eq!(
        t.activity(),
        &Activity::Limited {
            resets_at_s: 400,
            since_ms: 40_000
        }
    );
    assert_eq!(t.plan_limit(), Some(&weekly));
}
