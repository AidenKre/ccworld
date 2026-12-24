//! Tests of lines stamped before the end of the turn they land after (prompts, failures, starts,
//! stops and results): the end stands (R12, events in time order; R16, Done and Error clear
//! only by visiting or by working).

use super::tests::{BUSY, W, check_polls, done, quiet, run_polls};
use super::tests_ended::agents_out;
use crate::model::types::Activity;

#[test]
fn a_result_older_than_the_turns_end_leaves_done_alone() {
    check_polls(
        "late result",
        &["300 Stop"],
        "250 PostToolUse t=Bash",
        quiet(done(300)),
    );
}

#[test]
fn a_result_older_than_a_failure_leaves_the_error_alone() {
    let error = Activity::Error {
        message: "boom".to_owned(),
        since_ms: 300,
    };
    check_polls(
        "late result",
        &["300 StopFailure e=boom"],
        "250 PostToolUse t=Bash",
        (error, vec![]),
    );
}

#[test]
fn a_result_at_or_after_the_turns_end_works_again() {
    check_polls(
        "same time",
        &["300 Stop"],
        "300 PostToolUse t=Bash",
        quiet(W),
    );
    check_polls("later", &["300 Stop"], "350 PostToolUse t=Bash", quiet(W));
}

#[test]
fn a_subagents_result_older_than_the_turns_end_leaves_done_alone() {
    check_polls(
        "late subagent result",
        &["300 Stop"],
        "250 PostToolUse t=Bash a=a1",
        quiet(done(300)),
    );
}

#[test]
fn a_late_answer_to_a_subagents_prompt_still_clears_it_after_a_stop_with_background_tasks() {
    check_polls(
        "answer in time order",
        &["200 PermissionRequest t=Bash a=a1", "300 Stop bg=1"],
        "250 PostToolUse t=Bash a=a1",
        quiet(agents_out(300, 1)),
    );
}

#[test]
fn a_result_older_than_an_idle_note_leaves_done_alone() {
    check_polls(
        "late result",
        &["300 Notification n=idle_prompt"],
        "250 PostToolUse t=Bash",
        quiet(done(300)),
    );
}

#[test]
fn a_late_prompt_older_than_the_turns_end_leaves_done_alone() {
    check_polls(
        "late prompt",
        &["300 Stop"],
        "250 UserPromptSubmit",
        quiet(done(300)),
    );
}

#[test]
fn a_late_failure_older_than_the_turns_end_leaves_done_alone() {
    check_polls(
        "late failure",
        &["300 Stop"],
        "250 StopFailure e=boom",
        quiet(done(300)),
    );
}

#[test]
fn a_late_subagent_start_older_than_the_turns_end_leaves_done_alone() {
    check_polls(
        "late subagent start",
        &["300 Stop"],
        "250 SubagentStart a=a1",
        quiet(done(300)),
    );
    let (t, _) = run_polls(BUSY, &[&["300 Stop"], &["250 SubagentStart a=a1"]]);
    assert_eq!(t.subagents(), 0);
}

#[test]
fn a_prompt_stamped_exactly_at_the_turns_end_starts_a_new_turn() {
    check_polls(
        "same-time prompt",
        &["300 Stop"],
        "300 UserPromptSubmit",
        quiet(W),
    );
}

#[test]
fn a_session_start_older_than_the_turns_end_leaves_done_alone() {
    check_polls(
        "late session start",
        &["300 Stop"],
        "250 SessionStart s=startup",
        quiet(done(300)),
    );
    check_polls(
        "late compaction",
        &["300 Stop"],
        "250 PreCompact",
        quiet(done(300)),
    );
}

#[test]
fn a_session_start_at_or_after_the_turns_end_works_again() {
    check_polls(
        "later session start",
        &["300 Stop"],
        "350 SessionStart s=startup",
        quiet(Activity::Anchored { since_ms: 350 }),
    );
    check_polls(
        "later compaction",
        &["300 Stop"],
        "350 PreCompact",
        quiet(W),
    );
}

#[test]
fn a_late_stop_older_than_the_turns_end_keeps_its_time() {
    check_polls("late stop", &["300 Stop"], "250 Stop", quiet(done(300)));
}

#[test]
fn a_subagent_start_older_than_its_own_stop_does_not_count() {
    let (t, _) = run_polls(
        BUSY,
        &[&["200 SubagentStop a=a1"], &["100 SubagentStart a=a1"]],
    );
    assert_eq!(t.subagents(), 0);
}
