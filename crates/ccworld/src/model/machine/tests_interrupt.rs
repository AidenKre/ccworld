//! Tests of the `Interrupt` hook (R15): it rests an interrupted turn at once, and leaves alone
//! what it did not end.

use super::Step;
use super::fallback::IDLE_FALLBACK_MS;
use super::tests::{
    ASK, BASH, BUSY, IDLE, SUB_BASH, W, blk, check, done, error, errored, held, idle_since, perm,
    quiet, run_polls,
};
use crate::model::types::Activity;

fn anchored(since_ms: u64) -> Activity {
    Activity::Anchored { since_ms }
}

#[test]
fn an_interrupt_rests_a_running_or_waiting_turn() {
    check(
        "running turn",
        BUSY,
        &["100 UserPromptSubmit", "900 Interrupt s=user"],
        quiet(anchored(900)),
    );
    check(
        "Esc at a permission prompt",
        BUSY,
        &[BASH, "200 Interrupt s=user"],
        (anchored(200), vec![blk(perm("Bash"), 100)]),
    );
    check(
        "Esc at a question",
        BUSY,
        &[ASK, "200 Interrupt s=user"],
        (anchored(200), vec![blk(super::tests::Q, 100)]),
    );
}

#[test]
fn a_prompt_just_before_the_interrupt_is_a_queued_one_and_is_left_to_the_fallback() {
    check(
        "stamped with the interrupt",
        BUSY,
        &["900 UserPromptSubmit", "900 Interrupt s=user"],
        quiet(W),
    );
    check(
        "500 ms before",
        BUSY,
        &["400 UserPromptSubmit", "900 Interrupt s=user"],
        quiet(W),
    );
    check(
        "501 ms before",
        BUSY,
        &["399 UserPromptSubmit", "900 Interrupt s=user"],
        quiet(anchored(900)),
    );
    let late = |prompt: &'static str| run_polls(BUSY, &[&["900 Interrupt s=user"], &[prompt]]).0;
    assert_eq!(late("400 UserPromptSubmit").activity(), &W, "landed late");
    assert_eq!(
        late("399 UserPromptSubmit").activity(),
        &anchored(900),
        "the interrupted turn's own"
    );
}

#[test]
fn with_a_subagent_running_the_interrupt_is_left_to_the_fallback() {
    check(
        "a background agent goes on",
        BUSY,
        &["100 SubagentStart a=a1", "900 Interrupt s=user"],
        quiet(W),
    );
    check(
        "the main prompt stays for the transcript to close",
        BUSY,
        &["50 SubagentStart a=a1", BASH, "900 Interrupt s=user"],
        held(perm("Bash"), 100),
    );
    check(
        "a stopped agent holds nothing back",
        BUSY,
        &[
            "100 SubagentStart a=a1",
            "200 SubagentStop a=a1",
            "900 Interrupt",
        ],
        quiet(anchored(900)),
    );
}

#[test]
fn older_work_lines_that_land_late_do_not_end_the_rest() {
    for line in [
        "150 PostToolUse t=Bash",
        "150 PostToolUseFailure t=Bash",
        "150 PostToolUse t=Bash a=a1",
        "150 UserPromptSubmit",
        "150 PreCompact",
        "150 SessionStart s=compact",
    ] {
        let (t, _) = run_polls(BUSY, &[&["900 Interrupt s=user"], &[line]]);
        assert_eq!(t.activity(), &anchored(900), "{line}");
        // The same after a turn that had already ended.
        let polls: &[&[&str]] = &[&["100 Stop"], &["900 Interrupt s=user"], &[line]];
        assert_eq!(run_polls(BUSY, polls).0.activity(), &done(100), "{line}");
    }
    for line in ["950 PostToolUse t=Bash", "950 PreCompact"] {
        let (t, _) = run_polls(BUSY, &[&["900 Interrupt s=user"], &[line]]);
        assert_eq!(t.activity(), &W, "{line}");
    }
}

#[test]
fn an_older_result_still_answers_a_subagent_prompt_held_past_the_interrupt() {
    let (t, _) = run_polls(
        BUSY,
        &[
            &[SUB_BASH, "900 Interrupt s=user"],
            &["150 PostToolUse t=Bash d=ls a=a1"],
        ],
    );
    assert_eq!(t.activity(), &W);
}

/// The activity once the file has been idle since 800 for the fallback's whole wait.
fn after_fallback(events: &[&str]) -> Activity {
    let (mut t, _) = run_polls(BUSY, &[events]);
    let f = idle_since(800);
    t.step(&Step {
        now_ms: 800 + IDLE_FALLBACK_MS,
        file: &f,
        events: &[],
        transcript: None,
    });
    t.activity().clone()
}

#[test]
fn an_interrupt_that_changes_nothing_leaves_the_fallback_as_it_was() {
    let rested = anchored(800 + IDLE_FALLBACK_MS);
    for events in [
        ["100 SubagentStart a=a1", "900 Interrupt s=user"],
        ["700 UserPromptSubmit", "900 Interrupt s=user"],
    ] {
        assert_eq!(after_fallback(&events), rested, "{events:?}");
    }
}

#[test]
fn the_fallback_still_rests_a_queued_prompt_that_landed_after_the_interrupt() {
    let (mut t, _) = run_polls(BUSY, &[&["900 Interrupt"], &["700 UserPromptSubmit"]]);
    let f = idle_since(800);
    t.step(&Step {
        now_ms: 800 + IDLE_FALLBACK_MS,
        file: &f,
        events: &[],
        transcript: None,
    });
    assert_eq!(t.activity(), &anchored(800 + IDLE_FALLBACK_MS));
}

#[test]
fn an_interrupt_leaves_what_it_did_not_end() {
    check(
        "a subagent's prompt still waits",
        BUSY,
        &[SUB_BASH, "200 Interrupt s=user"],
        held(perm("Bash"), 100),
    );
    check(
        "a line a subagent names is not the main turn's",
        BUSY,
        &["200 Interrupt a=a1"],
        quiet(W),
    );
    check(
        "a finished turn",
        BUSY,
        &["100 Stop", "200 Interrupt"],
        quiet(done(100)),
    );
    check(
        "an error",
        BUSY,
        &["100 StopFailure e=x", "200 Interrupt"],
        (error("x", 100), vec![errored("x", 100)]),
    );
    check("a rest", IDLE, &["200 Interrupt"], quiet(anchored(0)));
}

#[test]
fn a_late_interrupt_line_does_not_end_newer_work() {
    let late = |first: &str| run_polls(BUSY, &[&[first], &["200 Interrupt"]]).0;
    assert_eq!(late("300 UserPromptSubmit").activity(), &W, "newer turn");
    assert_eq!(late("300 PostToolUse t=Bash").activity(), &W, "newer work");
}

#[test]
fn a_prompt_older_than_the_interrupt_does_not_open_again() {
    let polls = |prompt: &'static str| run_polls(BUSY, &[&["200 Interrupt"], &[prompt]]).0;
    let old = polls("150 PreToolUse t=Ask i=q1 d=which");
    assert_eq!(old.activity(), &anchored(200), "older prompt");
    let new = polls("250 PreToolUse t=Ask i=q1 d=which");
    assert_eq!(
        new.activity(),
        &Activity::Blocked {
            reason: super::tests::Q,
            since_ms: 250
        },
        "newer prompt"
    );
}

#[test]
fn work_stamped_long_before_the_interrupt_is_applied_after_a_clock_step_back() {
    // The clock stepped back after the interrupt: this line is stamped 60 s and 1 ms before it.
    let applied =
        |stamp: &'static str| run_polls(BUSY, &[&["100000 Interrupt s=user"], &[stamp]]).0;
    assert_eq!(
        applied("39999 PostToolUse t=Bash").activity(),
        &W,
        "more than 60 s before"
    );
    assert_eq!(
        applied("40000 PostToolUse t=Bash").activity(),
        &anchored(100_000),
        "exactly 60 s before is still the interrupted turn's"
    );
    assert_eq!(
        applied("40001 PostToolUse t=Bash").activity(),
        &anchored(100_000),
        "within 60 s before"
    );
}
