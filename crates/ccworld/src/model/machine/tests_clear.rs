//! Tests of what clears a prompt and what keeps it (R12): failures, repeats and stale lines.

use super::tests::{
    ASK, BASH, BUSY, PLAN, Q, SUB_BASH, W, bash_held, blk, blocked, check, error, errored, held,
    perm,
};

#[test]
fn a_stop_failure_clears_every_older_prompt() {
    let failed = |busy_prompt: &str, name| {
        let want = (
            error("x", 300),
            vec![blk(perm("Bash"), 100), errored("x", 300)],
        );
        check(name, BUSY, &[busy_prompt, "300 StopFailure e=x"], want);
    };
    failed(BASH, "main block");
    failed(SUB_BASH, "subagent block");
    check(
        "a newer prompt stays",
        BUSY,
        &["300 StopFailure e=x", "400 PermissionRequest t=Bash d=ls"],
        (
            blocked(perm("Bash"), 400),
            vec![errored("x", 300), blk(perm("Bash"), 400)],
        ),
    );
}

#[test]
fn a_failed_result_closes_a_question_or_plan_by_id() {
    check(
        "question",
        BUSY,
        &[ASK, "120 PostToolUseFailure t=Ask i=q1"],
        (W, vec![blk(Q, 100)]),
    );
    check(
        "plan",
        BUSY,
        &[
            "100 PreToolUse t=Plan i=p1",
            "120 PostToolUseFailure t=Plan i=p1",
        ],
        (W, vec![blk(PLAN, 100)]),
    );
    check(
        "another id",
        BUSY,
        &[ASK, "120 PostToolUseFailure t=Ask i=q2"],
        held(Q, 100),
    );
}

#[test]
fn repeats_keep_since_and_a_stale_stop_clears_nothing() {
    check(
        "repeated PermissionRequest",
        BUSY,
        &[BASH, "200 PermissionRequest t=Bash d=ls"],
        bash_held(),
    );
    check(
        "repeated question",
        BUSY,
        &[ASK, "130 PreToolUse t=Ask i=q1 d=which"],
        held(Q, 100),
    );
    check("stale Stop", BUSY, &[BASH, "90 Stop"], bash_held());
    check(
        "stale Stop with background tasks",
        BUSY,
        &[BASH, "90 Stop bg=1"],
        bash_held(),
    );
}
