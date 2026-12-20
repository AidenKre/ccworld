//! Tests of the `Interrupt` hook (R15): it rests an interrupted turn at once, and leaves alone
//! what it did not end.

use super::tests::{
    ASK, BASH, BUSY, IDLE, SUB_BASH, W, blk, check, done, error, errored, held, perm, quiet,
    run_polls,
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
        &["100 UserPromptSubmit", "200 Interrupt s=user"],
        quiet(anchored(200)),
    );
    check(
        "the turn began at the same instant",
        BUSY,
        &["200 UserPromptSubmit", "200 Interrupt s=user"],
        quiet(anchored(200)),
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
