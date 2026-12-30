//! A `Stop` while the session file still says busy is held until the file says the turn is
//! over (decision 0197).

use super::fallback::STOP_HOLD_MS;
use super::tests::{blocked, done, error, file, perm};
use super::{Step, Tracker};
use crate::claude::sessions::{SessionFile, SessionStatus};
use crate::claude::transcript::{ApiError, QuotaHit, TranscriptFacts};
use crate::events::EventLine;
use crate::model::types::Activity;

const BUSY: SessionStatus = SessionStatus::Busy;
const IDLE: SessionStatus = SessionStatus::Idle;
const STOP: u64 = 2_000;
const W: Activity = Activity::Working;

fn status(status: SessionStatus, updated_ms: u64) -> SessionFile {
    SessionFile {
        status_updated_at_ms: Some(updated_ms),
        ..file(Some(status))
    }
}

fn ev(ts_ms: u64, name: &str) -> EventLine {
    EventLine {
        ts_ms,
        event: name.into(),
        session_id: "s1".to_owned(),
        ..EventLine::default()
    }
}

/// A turn begun at 1 000 whose `Stop` at [`STOP`] was read while the file said `f`.
fn stopped(f: &SessionFile) -> Tracker {
    let mut t = Tracker::new(f, 0);
    poll(
        &mut t,
        STOP,
        f,
        &[ev(1_000, "UserPromptSubmit"), ev(STOP, "Stop")],
    );
    t
}

fn poll(t: &mut Tracker, now_ms: u64, file: &SessionFile, events: &[EventLine]) -> Activity {
    let out = t.step(&Step {
        now_ms,
        file,
        events,
        transcript: None,
    });
    assert!(
        matches!(
            t.activity(),
            Activity::Blocked { .. } | Activity::Error { .. }
        ) || out.is_empty()
    );
    t.activity().clone()
}

/// The state once the file turns idle after `events` came while the `Stop` was held.
fn after(events: &[EventLine]) -> Activity {
    let busy = status(BUSY, 1_000);
    let mut t = stopped(&busy);
    poll(&mut t, 3_000, &busy, events);
    poll(&mut t, 4_000, &status(IDLE, 3_500), &[])
}

#[test]
fn the_stop_is_held_while_the_file_says_busy_and_dated_at_the_stop() {
    let busy = status(BUSY, 1_000);
    let mut t = stopped(&busy);
    assert_eq!(t.activity(), &W);
    assert_eq!(t.turn_started_ms(), Some(1_000));
    assert_eq!(poll(&mut t, STOP + STOP_HOLD_MS - 1, &busy, &[]), W);
    assert_eq!(poll(&mut t, 9_000, &status(IDLE, 8_000), &[]), done(STOP));
    assert_eq!(t.turn_started_ms(), None);
}

#[test]
fn a_file_that_does_not_say_busy_since_before_the_stop_is_done_at_once() {
    let rows = [
        status(IDLE, 1_000),
        status(SessionStatus::Waiting, 1_000),
        status(SessionStatus::Other, 1_000),
        status(BUSY, STOP + 1),
        file(Some(BUSY)),
        file(None),
    ];
    for f in rows {
        assert_eq!(stopped(&f).activity(), &done(STOP), "{f:?}");
    }
    assert_eq!(stopped(&status(BUSY, STOP)).activity(), &W);
}

#[test]
fn a_held_stop_is_released_by_any_status_that_is_not_busy_or_a_new_turn() {
    for s in [IDLE, SessionStatus::Waiting, SessionStatus::Other] {
        let mut t = stopped(&status(BUSY, 1_000));
        assert_eq!(poll(&mut t, 3_000, &status(s, 1_500), &[]), done(STOP));
    }
    let mut t = stopped(&status(BUSY, 1_000));
    assert_eq!(poll(&mut t, 3_000, &file(None), &[]), done(STOP));
}

#[test]
fn a_file_that_never_changes_is_done_at_the_cap() {
    let busy = status(BUSY, 1_000);
    let mut t = stopped(&busy);
    assert_eq!(poll(&mut t, STOP + STOP_HOLD_MS, &busy, &[]), done(STOP));
}

#[test]
fn a_status_of_a_later_turn_drops_the_held_stop() {
    for s in [BUSY, SessionStatus::Waiting] {
        let mut t = stopped(&status(BUSY, 1_000));
        assert_eq!(poll(&mut t, 3_000, &status(s, STOP + 1), &[]), W);
        // No Done for the dropped turn: the idle fallback rests it.
        let idle = status(IDLE, 4_000);
        assert_eq!(
            poll(&mut t, 20_000, &idle, &[]),
            Activity::Anchored { since_ms: 20_000 },
        );
    }
}

#[test]
fn work_that_goes_on_drops_the_held_stop() {
    for name in [
        "UserPromptSubmit",
        "PostToolUse",
        "SubagentStart",
        "PreCompact",
    ] {
        let mut e = ev(2_500, name);
        e.agent_id = (name == "SubagentStart").then(|| "a1".to_owned());
        assert_eq!(after(&[e]), W, "{name}");
    }
    let mut failed = ev(2_500, "StopFailure");
    failed.error = Some("rate_limit".to_owned());
    assert_eq!(after(&[failed]), W);
}

#[test]
fn an_error_a_prompt_and_a_clear_replace_the_held_stop() {
    let mut failed = ev(2_500, "StopFailure");
    failed.error = Some("overloaded".to_owned());
    assert_eq!(after(&[failed]), error("overloaded", 2_500));
    let mut asks = ev(2_500, "PermissionRequest");
    asks.tool = Some("Bash".to_owned());
    assert_eq!(after(&[asks]), blocked(perm("Bash"), 2_500));
    for name in ["SessionStart", "Interrupt"] {
        assert_eq!(
            after(&[ev(2_500, name)]),
            Activity::Anchored { since_ms: 2_500 },
            "{name}"
        );
    }
}

#[test]
fn lines_older_than_the_held_stop_and_passing_ones_leave_it() {
    for name in [
        "UserPromptSubmit",
        "PostToolUse",
        "SubagentStart",
        "Stop",
        "Interrupt",
    ] {
        let mut e = ev(1_500, name);
        e.agent_id = (name == "SubagentStart").then(|| "a1".to_owned());
        assert_eq!(after(&[e]), done(STOP), "{name}");
    }
    // Claude Code's own side agents stop after the turn, and ccworld saw none of them start.
    let mut side = ev(2_500, "SubagentStop");
    side.agent_id = Some("a9".to_owned());
    assert_eq!(after(&[side]), done(STOP));
}

#[test]
fn a_second_stop_is_held_from_its_own_time() {
    assert_eq!(after(&[ev(2_500, "Stop")]), done(2_500));
}

#[test]
fn an_idle_notice_ends_the_hold_at_the_stop() {
    let mut idle = ev(2_500, "Notification");
    idle.note = Some("idle_prompt".to_owned());
    let busy = status(BUSY, 1_000);
    let mut t = stopped(&busy);
    let mut old = idle.clone();
    old.ts_ms = 1_500;
    assert_eq!(poll(&mut t, 3_000, &busy, &[old]), W);
    assert_eq!(poll(&mut t, 3_000, &busy, &[idle]), done(STOP));
}

#[test]
fn only_a_reply_in_the_transcript_after_the_stop_drops_it() {
    let busy = status(BUSY, 1_000);
    let reply = TranscriptFacts {
        output: vec![(STOP + 1, 5)],
        ..TranscriptFacts::default()
    };
    let last_words = TranscriptFacts {
        output: vec![(STOP - 1, 5)],
        last_line_ms: Some(STOP + 1),
        ..TranscriptFacts::default()
    };
    for (facts, want) in [(reply, W), (last_words, done(STOP))] {
        let mut t = stopped(&busy);
        t.step(&Step {
            now_ms: 3_000,
            file: &busy,
            events: &[],
            transcript: Some(&facts),
        });
        assert_eq!(poll(&mut t, 4_000, &status(IDLE, 3_500), &[]), want);
    }
}

#[test]
fn an_error_the_turn_got_past_stays_past_during_the_hold() {
    let busy = status(BUSY, 1_000);
    for kind in ["overloaded", "rate_limit"] {
        let facts = TranscriptFacts {
            api_error: Some(ApiError {
                kind: kind.to_owned(),
                ts_ms: 1_500,
                quota: None,
            }),
            ..TranscriptFacts::default()
        };
        let mut t = stopped(&busy);
        for now_ms in [3_000, 200_000] {
            t.step(&Step {
                now_ms,
                file: &busy,
                events: &[],
                transcript: Some(&facts),
            });
            assert_eq!(t.activity(), &W, "{kind} at {now_ms}");
        }
    }
}

#[test]
fn a_stop_replayed_after_the_cap_is_done_on_the_first_poll() {
    let busy = status(BUSY, 1_000);
    let mut t = Tracker::new(&busy, STOP + STOP_HOLD_MS);
    let events = [ev(1_000, "UserPromptSubmit"), ev(STOP, "Stop")];
    let now = STOP + STOP_HOLD_MS;
    assert_eq!(poll(&mut t, now, &busy, &events), done(STOP));
}

#[test]
fn a_stop_during_a_plan_limit_is_not_held() {
    let busy = status(BUSY, 1_000);
    let facts = TranscriptFacts {
        api_error: Some(ApiError {
            kind: "rate_limit".to_owned(),
            ts_ms: 1_500,
            quota: Some(QuotaHit {
                window: "5h".to_owned(),
                resets_at_s: 100,
                hit_ms: 1_500,
            }),
        }),
        ..TranscriptFacts::default()
    };
    let mut t = Tracker::new(&busy, 0);
    t.step(&Step {
        now_ms: 1_600,
        file: &busy,
        events: &[ev(1_000, "UserPromptSubmit")],
        transcript: Some(&facts),
    });
    assert!(matches!(t.activity(), Activity::Limited { .. }));
    assert_eq!(poll(&mut t, STOP, &busy, &[ev(STOP, "Stop")]), done(STOP));
}

#[test]
fn a_held_stop_tells_the_turns_times_only_once_it_is_done() {
    let busy = status(BUSY, 1_000);
    let mut t = stopped(&busy);
    assert_eq!(t.finished_turn(), None);
    poll(&mut t, 4_000, &status(IDLE, 3_500), &[]);
    assert_eq!(t.finished_turn(), Some((1_000, STOP)));
}

#[test]
fn a_turn_sent_back_to_work_by_its_stop_hooks_is_timed_to_its_last_stop() {
    let mut t = stopped(&status(BUSY, 1_000));
    let events = [ev(2_500, "PostToolUse"), ev(3_000, "Stop")];
    poll(&mut t, 3_100, &status(BUSY, 1_000), &events);
    assert_eq!(t.finished_turn(), None);
    poll(&mut t, 4_000, &status(IDLE, 3_500), &[]);
    assert_eq!(t.finished_turn(), Some((1_000, 3_000)));
}
