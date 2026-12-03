//! Tests that a prompt line landing a poll late is refused only when its own call already
//! has a result, never because a parallel sibling call finished.

use super::tests::{BUSY, Q, W, blk, blocked, check_polls, done, held, perm, quiet, run_polls};

#[test]
fn a_parallel_siblings_result_does_not_hide_a_late_prompt() {
    let bash = || held(perm("Bash"), 100);
    let first = ["130 PostToolUse t=Read d=x"];
    check_polls(
        "another tool",
        &first,
        "100 PermissionRequest t=Bash d=y",
        bash(),
    );
    check_polls(
        "an older result",
        &["90 PostToolUse t=Bash"],
        "100 PermissionRequest t=Bash",
        bash(),
    );
    let ask = ["130 PostToolUse t=Ask i=q1"];
    check_polls(
        "another call id",
        &ask,
        "100 PreToolUse t=Ask i=q2",
        held(Q, 100),
    );
    check_polls(
        "an older result, notice",
        &["6000 PostToolUse t=Bash"],
        "6100 Notification n=permission_prompt",
        held(perm("permission"), 6100),
    );
}

#[test]
fn a_late_prompt_of_an_answered_call_is_refused() {
    check_polls(
        "same tool",
        &["130 PostToolUse t=Bash d=y"],
        "100 PermissionRequest t=Bash d=y",
        quiet(W),
    );
    check_polls(
        "same tool, same time",
        &["100 PostToolUse t=Bash"],
        "100 PermissionRequest t=Bash",
        quiet(W),
    );
    check_polls(
        "same call id",
        &["130 PostToolUse t=Ask i=q1"],
        "100 PreToolUse t=Ask i=q1",
        quiet(W),
    );
    check_polls(
        "notice, same time",
        &["6100 PostToolUse t=Bash"],
        "6100 Notification n=permission_prompt",
        quiet(W),
    );
    check_polls(
        "after the turn",
        &["200 Stop"],
        "150 PermissionRequest t=Bash",
        quiet(done(200)),
    );
}

#[test]
fn a_turns_end_forgets_its_calls() {
    let first = ["130 PostToolUse t=Ask i=q1", "200 Stop"];
    check_polls(
        "reused id",
        &first,
        "300 PreToolUse t=Ask i=q1",
        held(Q, 300),
    );
    check_polls(
        "line at the stop",
        &first,
        "200 PermissionRequest t=Bash",
        held(perm("Bash"), 200),
    );
    check_polls(
        "older line",
        &first,
        "190 PreToolUse t=Ask i=q1",
        quiet(done(200)),
    );
}

#[test]
fn only_the_newest_call_ids_are_remembered() {
    let late = |results: usize| {
        let lines: Vec<String> = (0..results)
            .map(|i| format!("130 PostToolUse t=Ask i=q{i}"))
            .collect();
        let first: Vec<&str> = lines.iter().map(String::as_str).collect();
        run_polls(BUSY, &[&first, &["100 PreToolUse t=Ask i=q0"]])
    };
    assert_eq!(late(64).0.activity(), &W);
    let (t, out) = late(65);
    assert_eq!((t.activity(), out), (&blocked(Q, 100), vec![blk(Q, 100)]));
}
