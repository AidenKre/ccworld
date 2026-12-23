//! Tests of the last sign of life: each source alone, and the newest of all.

use super::tests::{idle_since, run_polls};
use super::{Step, Tracker};
use crate::claude::transcript::TranscriptFacts;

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
