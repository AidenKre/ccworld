//! Tests of the last sign of life: each source alone, and the newest of all.

use super::tests::{idle_since, run_polls};
use super::{Step, Tracker};
use crate::claude::sessions::{SessionFile, SessionStatus};
use crate::claude::transcript::TranscriptFacts;
use crate::model::types::{Activity, BlockReason};

/// Steps `t` once with a transcript whose newest line is at `line_ms`.
fn lines(t: &mut Tracker, line_ms: u64) {
    let file = idle_since(0);
    let facts = TranscriptFacts {
        last_line_ms: Some(line_ms),
        ..TranscriptFacts::default()
    };
    t.step(&Step {
        now_ms: 60_000,
        file: &file,
        events: &[],
        transcript: Some(&facts),
    });
}

#[test]
fn a_new_tracker_knows_no_sign() {
    let (t, _) = run_polls(true, &[]);
    assert_eq!(t.sign_ms(), None);
}

#[test]
fn every_hook_event_of_the_session_and_its_subagents_is_a_sign() {
    for event in [
        "100 UserPromptSubmit",
        "100 PostToolUse t=Bash",
        "100 PostToolUse t=Bash a=a1",
        "100 SubagentStart a=a1",
        "100 SubagentStop a=a1",
        "100 Interrupt",
        "100 SessionEnd",
    ] {
        let (t, _) = run_polls(true, &[&[event]]);
        assert_eq!(t.sign_ms(), Some(100), "{event}");
    }
}

#[test]
fn a_transcript_line_is_a_sign() {
    let (mut t, _) = run_polls(true, &[]);
    lines(&mut t, 200);
    assert_eq!(t.sign_ms(), Some(200));
}

#[test]
fn the_newest_sign_of_all_is_kept() {
    let (mut t, _) = run_polls(true, &[&["300 PostToolUse t=Bash"]]);
    lines(&mut t, 200);
    assert_eq!(t.sign_ms(), Some(300));
    lines(&mut t, 500);
    assert_eq!(t.sign_ms(), Some(500));
    // An older line or a late event moves it back no more than a newer one holds it.
    lines(&mut t, 400);
    assert_eq!(t.sign_ms(), Some(500));
    let (t, _) = run_polls(
        true,
        &[&["700 PostToolUse t=Bash"], &["600 PostToolUse t=Bash"]],
    );
    assert_eq!(t.sign_ms(), Some(700));
}

/// Steps `t` at `now_ms` with the session file at `status` since `updated_ms`.
fn status(t: &mut Tracker, status: SessionStatus, updated_ms: u64, now_ms: u64) {
    let file = SessionFile {
        status: Some(status),
        ..idle_since(updated_ms)
    };
    t.step(&Step {
        now_ms,
        file: &file,
        events: &[],
        transcript: None,
    });
}

#[test]
fn an_approval_told_only_by_the_file_is_a_sign_at_the_polls_time() {
    for event in [
        "100 PermissionRequest t=Bash",
        "100 PermissionRequest t=Bash a=a1",
    ] {
        let (mut t, _) = run_polls(true, &[&[event]]);
        status(&mut t, SessionStatus::Waiting, 100, 200);
        assert_eq!(t.sign_ms(), Some(100), "still blocked");
        status(&mut t, SessionStatus::Busy, 700_000, 700_500);
        assert_eq!(t.activity(), &Activity::Working, "{event}");
        assert_eq!(t.sign_ms(), Some(700_500), "{event}");
    }
}

#[test]
fn a_wait_read_without_hooks_that_ends_is_a_sign() {
    let (mut t, _) = run_polls(true, &[]);
    status(&mut t, SessionStatus::Waiting, 100, 200);
    let waiting = Activity::Blocked {
        reason: BlockReason::Waiting,
        since_ms: 100,
    };
    assert_eq!(t.activity(), &waiting);
    status(&mut t, SessionStatus::Busy, 700_000, 700_500);
    assert_eq!(t.sign_ms(), Some(700_500));
}

#[test]
fn an_answer_told_by_an_event_is_a_sign_at_the_events_time() {
    let (t, _) = run_polls(
        true,
        &[
            &["100 PermissionRequest t=Bash"],
            &["300 PostToolUse t=Bash"],
        ],
    );
    assert_eq!(t.sign_ms(), Some(300));
}
