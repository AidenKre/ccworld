//! Adversarial edges of spec rows R14 to R16: errors racing each other, plan limits at the
//! ends of the clock, the idle fallback at its boundaries, and which states a visit touches.

use super::{activity, file, run, status, step, transitions};
use crate::claude::sessions::SessionStatus;
use crate::claude::transcript::{ApiError, QuotaHit, TranscriptFacts};
use crate::model::machine::{Step, Tracker};
use crate::model::types::{Activity, PlanLimit, Transition};

/// Final activity and every transition of `polls` from a busy start.
fn ends(polls: &[&str]) -> (Activity, Vec<Transition>) {
    let (t, out) = run("busy", polls);
    (t.activity().clone(), out)
}

#[test]
fn a_rate_limit_retried_and_failing_again_waits_from_the_newer_error() {
    let polls = [
        "2000 busy - | | err=1000:rate_limit line=1000",
        "50000 busy - | | err=50000:rate_limit line=50000",
        "61000 busy -",
        "109999 busy -",
    ];
    assert_eq!(ends(&polls), (Activity::Working, vec![]));
    let mut later = polls.to_vec();
    later.push("110000 busy -");
    assert_eq!(
        ends(&later),
        (
            activity("error:rate_limit:50000"),
            transitions("errored:rate_limit:50000")
        )
    );
}

#[test]
fn a_quota_after_a_pending_rate_limit_never_errs() {
    let polls = [
        "2000 busy - | | err=1000:rate_limit line=1000",
        "30000 idle 29000 | | quota=30000",
        "95000 idle 29000",
    ];
    assert_eq!(
        ends(&polls),
        (activity("limited:30000"), transitions("limit:30000"))
    );
}

#[test]
fn error_survives_a_visit_and_the_idle_fallback() {
    let polls = [
        "1000 busy - | 1000 UserPromptSubmit, 1500 StopFailure e=server_error",
        "visit 2000",
        "60000 idle 1600",
        "visit 61000",
    ];
    assert_eq!(
        ends(&polls),
        (
            activity("error:server_error:1500"),
            transitions("errored:server_error:1500")
        )
    );
}

#[test]
fn error_clears_once_the_session_works_again() {
    let polls = [
        "1000 busy - | 1000 UserPromptSubmit, 1500 StopFailure e=server_error",
        "3000 busy - | 3000 UserPromptSubmit",
    ];
    assert_eq!(ends(&polls).0, Activity::Working);
    let tool = [
        "1000 busy - | 1000 UserPromptSubmit, 1500 StopFailure e=server_error",
        "3000 busy - | 3000 PostToolUse t=Read",
    ];
    assert_eq!(ends(&tool).0, Activity::Working);
}

#[test]
fn error_without_hooks_is_not_cleared_by_a_newer_idle_status() {
    let polls = [
        "1500 idle 1000 | | err=1200:server_error line=1200",
        "5000 idle 4000",
        "visit 6000",
        "90000 idle 4000",
    ];
    assert_eq!(ends(&polls).0, activity("error:server_error:1200"));
}

#[test]
fn an_idle_prompt_does_not_turn_an_error_into_done() {
    let polls = ["1000 busy - | 1000 UserPromptSubmit, 1500 StopFailure e=server_error"];
    let (mut t, _) = run("busy", &polls);
    let note = crate::events::EventLine {
        ts_ms: 2500,
        event: "Notification".into(),
        session_id: "s1".to_owned(),
        note: Some("idle_prompt".to_owned()),
        ..crate::events::EventLine::default()
    };
    let f = file(status("busy"), None);
    t.step(&Step {
        now_ms: 3000,
        file: &f,
        events: &[note],
        transcript: None,
    });
    assert_eq!(t.activity(), &activity("error:server_error:1500"));
}

/// A tracker made Limited by a quota resetting at `resets_at_s`, polled once at `now_ms`.
fn limited(resets_at_s: u64, now_ms: u64) -> (Tracker, Vec<Transition>) {
    let mut t = Tracker::new(&file(Some(SessionStatus::Busy), None), 0);
    let facts = TranscriptFacts {
        api_error: Some(ApiError {
            ts_ms: 1000,
            kind: "rate_limit".to_owned(),
            quota: Some(QuotaHit {
                window: "seven_day".to_owned(),
                resets_at_s,
                hit_ms: 1000,
            }),
        }),
        ..TranscriptFacts::default()
    };
    let f = file(Some(SessionStatus::Idle), Some(900));
    let out = t.step(&Step {
        now_ms,
        file: &f,
        events: &[],
        transcript: Some(&facts),
    });
    (t, out)
}

#[test]
fn a_reset_time_past_the_clock_holds_the_limit_without_overflow() {
    let (t, out) = limited(u64::MAX, u64::MAX - 1);
    assert_eq!(
        t.activity(),
        &Activity::Limited {
            resets_at_s: u64::MAX,
            since_ms: 1000
        }
    );
    let limit = PlanLimit {
        window: "seven_day".to_owned(),
        resets_at_s: u64::MAX,
        hit_ms: 1000,
    };
    assert_eq!(t.plan_limit(), Some(&limit));
    assert_eq!(
        out,
        vec![Transition::PlanLimitHit {
            limit,
            since_ms: 1000
        }]
    );
}

#[test]
fn a_reset_time_of_zero_is_already_lifted() {
    let (t, out) = limited(0, 2000);
    // Without hooks the idle status alone ends the turn (R13); the quota adds nothing.
    assert_eq!(t.activity(), &Activity::Done { since_ms: 900 });
    assert_eq!((t.plan_limit(), out), (None, vec![]));
}

#[test]
fn limited_anchors_at_the_exact_reset_millisecond_and_not_before() {
    let (mut t, _) = limited(10, 2000);
    let f = file(Some(SessionStatus::Idle), Some(900));
    let poll = |t: &mut Tracker, now_ms| {
        t.step(&Step {
            now_ms,
            file: &f,
            events: &[],
            transcript: None,
        })
    };
    assert_eq!(poll(&mut t, 9_999), vec![]);
    assert!(matches!(t.activity(), Activity::Limited { .. }));
    assert!(t.plan_limit().is_some());
    assert_eq!(poll(&mut t, 10_000), vec![]);
    assert_eq!(t.activity(), &Activity::Anchored { since_ms: 10_000 });
    assert_eq!(t.plan_limit(), None);
}

#[test]
fn a_visit_leaves_limited_alone() {
    let (mut t, _) = limited(10, 2000);
    t.visit(3000);
    assert!(matches!(t.activity(), Activity::Limited { .. }));
    assert!(!t.activity().needs_attention());
}

#[test]
fn idle_fallback_counts_from_a_status_change_stamped_in_the_future() {
    // A status clock ahead of ours must not anchor before five seconds of its own time pass.
    let polls = [
        "1000 busy - | 1000 UserPromptSubmit",
        "7000 idle 9000",
        "13999 idle 9000",
    ];
    assert_eq!(ends(&polls).0, Activity::Working);
    let polls = [
        "1000 busy - | 1000 UserPromptSubmit",
        "7000 idle 9000",
        "14000 idle 9000",
    ];
    assert_eq!(ends(&polls).0, activity("anchored:14000"));
}

#[test]
fn idle_fallback_ignores_a_late_event_older_than_the_status_change() {
    let polls = [
        "1000 busy - | 1000 UserPromptSubmit",
        "7000 idle 2000 | 1500 PostToolUse t=Read",
    ];
    assert_eq!(ends(&polls).0, activity("anchored:7000"));
}

#[test]
fn idle_fallback_ignores_an_event_stamped_exactly_at_the_status_change() {
    let polls = [
        "1000 busy - | 1000 UserPromptSubmit",
        "7000 idle 2000 | 2000 PostToolUse t=Read",
    ];
    assert_eq!(ends(&polls).0, activity("anchored:7000"));
}

#[test]
fn idle_fallback_waits_again_after_an_event_a_millisecond_newer() {
    let polls = [
        "1000 busy - | 1000 UserPromptSubmit",
        "9000 idle 2000 | 2001 PostToolUse t=Read",
        "60000 idle 2000",
    ];
    assert_eq!(ends(&polls).0, Activity::Working);
}

#[test]
fn idle_fallback_leaves_a_blocked_session_alone() {
    let polls = [
        "1000 busy - | 1000 PermissionRequest t=Bash i=u1",
        "60000 idle 2000",
    ];
    assert_eq!(ends(&polls).0, activity("blocked:Bash:1000"));
}

#[test]
fn an_anchored_session_from_the_idle_fallback_ignores_visits() {
    let polls = [
        "1000 busy - | 1000 UserPromptSubmit",
        "7000 idle 2000",
        "visit 8000",
    ];
    assert_eq!(ends(&polls).0, activity("anchored:7000"));
}

#[test]
fn a_second_visit_keeps_the_first_visits_time() {
    let polls = ["1000 busy - | 1000 Stop", "visit 2000", "visit 9000"];
    assert_eq!(ends(&polls).0, activity("anchored:2000"));
}

#[test]
fn a_visit_before_the_done_arrives_does_not_anchor_it() {
    let (mut t, _) = run("busy", &["1000 busy - | 1000 UserPromptSubmit"]);
    t.visit(1500);
    assert_eq!(t.activity(), &Activity::Working);
    step(&mut t, "3000 busy - | 2000 Stop");
    assert_eq!(t.activity(), &activity("done:2000"));
    assert!(t.activity().needs_attention());
}
