//! Tests of parallel prompts: each call's prompt is its own, a prompt line landing a poll late
//! is refused only when its own call already has a result, and what is remembered about
//! answered calls stays bounded.

use super::tests::{
    BUSY, Q, W, Want, blk, blocked, check, check_polls, done, held, perm, quiet, run_polls,
};
use super::{MAX_ANSWERED, Tracker};

pub(super) const A1: &str = "100 PermissionRequest t=Bash d=npm a=a1";
const A1_DONE: &str = "900 PostToolUse t=Bash d=npm a=a1";
const A2_BASH: &str = "105 PermissionRequest t=Bash d=cargo a=a2";
const A2_BASH_DONE: &str = "950 PostToolUse t=Bash d=cargo a=a2";
pub(super) const A2_EDIT: &str = "105 PermissionRequest t=Edit d=f a=a2";
pub(super) const A2_EDIT_DONE: &str = "950 PostToolUse t=Edit d=f a=a2";

/// Rows `name: [events] => want;`, each run on a fresh busy tracker in one poll.
macro_rules! rows {
    ($($name:literal: [$($e:expr),*] => $want:expr;)*) => {
        $(check($name, BUSY, &[$($e),*], $want);)*
    };
}

fn told(tool: &str, since_ms: u64, activity: super::Activity) -> Want {
    (activity, vec![blk(perm(tool), since_ms)])
}

#[test]
fn parallel_subagents_stay_blocked_until_both_are_answered() {
    let bash = |since| blocked(perm("Bash"), since);
    rows! {
        "same tool, a1 answered": [A1, A2_BASH, A1_DONE] => told("Bash", 100, bash(105));
        "same tool, a2 answered": [A1, A2_BASH, A2_BASH_DONE] => told("Bash", 100, bash(100));
        "same tool, a1 then a2": [A1, A2_BASH, A1_DONE, A2_BASH_DONE] => told("Bash", 100, W);
        "same tool, a2 then a1": [A1, A2_BASH, A2_BASH_DONE, A1_DONE] => told("Bash", 100, W);
        "other tools, a1 answered": [A1, A2_EDIT, A1_DONE]
            => told("Bash", 100, blocked(perm("Edit"), 105));
        "other tools, a2 answered": [A1, A2_EDIT, A2_EDIT_DONE] => told("Bash", 100, bash(100));
        "other tools, a1 then a2": [A1, A2_EDIT, A1_DONE, A2_EDIT_DONE] => told("Bash", 100, W);
        "other tools, a2 then a1": [A1, A2_EDIT, A2_EDIT_DONE, A1_DONE] => told("Bash", 100, W);
    }
}

#[test]
fn parallel_calls_of_one_tool_are_answered_one_by_one() {
    let web = |since| blocked(perm("WebFetch"), since);
    let a = "100 PermissionRequest t=WebFetch d=a.com";
    let b = "101 PermissionRequest t=WebFetch d=b.com";
    let (a_id, b_id) = (
        "100 PermissionRequest t=WebFetch i=wa",
        "101 PermissionRequest t=WebFetch i=wb",
    );
    let a_done = "900 PostToolUse t=WebFetch d=a.com";
    let b_done = "950 PostToolUse t=WebFetch d=b.com";
    let (a_done_id, b_done_id) = (
        "900 PostToolUse t=WebFetch i=wa d=a.com",
        "950 PostToolUse t=WebFetch i=wb d=b.com",
    );
    let (a_by_id, b_by_id) = (
        "900 PostToolUse t=WebFetch i=wa",
        "950 PostToolUse t=WebFetch i=wb",
    );
    rows! {
        "a answered": [a, b, a_done] => told("WebFetch", 100, web(101));
        "b answered": [a, b, b_done] => told("WebFetch", 100, web(100));
        "a then b": [a, b, a_done, b_done] => told("WebFetch", 100, W);
        "b then a": [a, b, b_done, a_done] => told("WebFetch", 100, W);
        "results with ids, a answered": [a, b, a_done_id] => told("WebFetch", 100, web(101));
        "results with ids, b then a": [a, b, b_done_id, a_done_id] => told("WebFetch", 100, W);
        "both with ids, a answered": [a_id, b_id, a_by_id] => told("WebFetch", 100, web(101));
        "both with ids, b answered": [a_id, b_id, b_by_id] => told("WebFetch", 100, web(100));
        "both with ids, b then a": [a_id, b_id, b_by_id, a_by_id] => told("WebFetch", 100, W);
        "a notice while blocked opens nothing": ["100 PermissionRequest t=Bash d=ls",
            "6100 Notification n=permission_prompt", "6200 PostToolUse t=Bash d=ls"]
            => told("Bash", 100, W);
    }
}

#[test]
fn a_parallel_siblings_result_does_not_hide_a_late_prompt() {
    let bash = || held(perm("Bash"), 100);
    check_polls(
        "an older result with an id",
        &["90 PostToolUse t=Bash i=b1 d=x"],
        "100 PermissionRequest t=Bash d=x",
        held(perm("Bash"), 100),
    );
    check_polls(
        "another tool",
        &["130 PostToolUse t=Read d=x"],
        "100 PermissionRequest t=Bash d=y",
        bash(),
    );
    check_polls(
        "another detail",
        &["130 PostToolUse t=Read d=x"],
        "100 PermissionRequest t=Read d=y",
        held(perm("Read"), 100),
    );
    check_polls(
        "an older result",
        &["90 PostToolUse t=Bash"],
        "100 PermissionRequest t=Bash",
        bash(),
    );
    check_polls(
        "another call id",
        &["130 PostToolUse t=Ask i=q1"],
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
        "same call",
        &["130 PostToolUse t=Bash d=y"],
        "100 PermissionRequest t=Bash d=y",
        quiet(W),
    );
    check_polls(
        "same call, same time",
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
fn only_the_newest_results_are_remembered() {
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

/// `n` subagents, one every `gap_ms`, each starting, using a tool and stopping, while a
/// background task keeps every main `Stop` from ending the turn.
fn subagent_day(n: usize, gap_ms: usize) -> Tracker {
    let mut lines = Vec::new();
    for i in 0..n {
        let ts = i * gap_ms;
        lines.push(format!("{ts} SubagentStart a=a{i}"));
        lines.push(format!("{ts} PostToolUse t=Read d=x a=a{i}"));
        lines.push(format!("{ts} SubagentStop a=a{i}"));
        lines.push(format!("{ts} Stop bg=1"));
    }
    let events: Vec<&str> = lines.iter().map(String::as_str).collect();
    run_polls(BUSY, &[&events]).0
}

fn kept(t: &Tracker, agent: &str) -> bool {
    t.answered.contains_key(&Some(agent.to_owned()))
}

#[test]
fn answers_stay_bounded_while_background_tasks_run() {
    // 1 s apart: a499 stopped at 499 s; those within 60 s of it (a439 on) and the main agent.
    let t = subagent_day(500, 1000);
    assert_eq!(t.answered.len(), 62);
    assert!(kept(&t, "a439") && !kept(&t, "a438"));
    // All within one second: the cap keeps the main agent and the 255 newest subagents.
    let t = subagent_day(500, 1);
    assert_eq!(t.answered.len(), MAX_ANSWERED);
    assert!(kept(&t, "a245") && !kept(&t, "a244") && t.answered.contains_key(&None));
    assert_eq!(subagent_day(255, 1).answered.len(), 256);
    let t = subagent_day(256, 1);
    assert_eq!(t.answered.len(), 256);
    assert!(kept(&t, "a1") && !kept(&t, "a0"));
}

#[test]
fn a_stopped_subagent_keeps_only_its_end() {
    let (t, _) = run_polls(
        BUSY,
        &[&["10 PostToolUse t=Read a=a1", "20 SubagentStop a=a1"]],
    );
    let a1 = &t.answered[&Some("a1".to_owned())];
    assert_eq!((a1.ended_ms, a1.results.len()), (Some(20), 0));
    let events = [
        "0 SubagentStop a=a1",
        "1 SubagentStop a=a2",
        "60001 SessionEnd",
    ];
    let (t, _) = run_polls(BUSY, &[&events]);
    assert_eq!(
        t.answered.keys().collect::<Vec<_>>(),
        [&Some("a2".to_owned())]
    );
}

#[test]
fn a_result_closes_its_own_block_before_a_notice_block() {
    // The notice stands in for a missed PermissionRequest, so it names no tool of its own.
    let notice_then_bash = [
        "6000 Notification n=permission_prompt",
        "7000 PermissionRequest t=Bash d=y",
    ];
    let bash_done = "8000 PostToolUse t=Bash d=y i=b2";
    check_polls(
        "own block closed",
        &notice_then_bash,
        bash_done,
        quiet(blocked(perm("permission"), 6000)),
    );
    let polls: [&[&str]; 3] = [
        &notice_then_bash,
        &[bash_done],
        &["9000 PostToolUse t=Read i=r9"],
    ];
    let (t, out) = run_polls(BUSY, &polls);
    assert_eq!(
        (t.activity(), out),
        (&W, vec![]),
        "next result clears notice"
    );
}

#[test]
fn a_result_closes_a_notice_block_left_alone() {
    check_polls(
        "notice block alone",
        &["6000 Notification n=permission_prompt"],
        "8000 PostToolUse t=Bash d=y i=b2",
        quiet(W),
    );
}
