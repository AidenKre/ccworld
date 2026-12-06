//! A `waiting` status without hooks is a block of unknown kind, cleared by the next busy or idle.

use super::{activity, run, transitions};
use crate::model::types::Activity;

/// `(start status, polls, final activity, every transition)`.
fn check(name: &str, start: &str, polls: &[&str], want: &str, want_out: &str) {
    let (t, out) = run(start, polls);
    assert_eq!(t.activity(), &activity(want), "{name}: activity");
    assert_eq!(out, transitions(want_out), "{name}: transitions");
}

#[test]
fn an_approval_as_claude_code_writes_it_ends_done() {
    // idle, busy, waiting, busy, idle: the statuses written around one approval.
    let polls = [
        "2000 busy 1500",
        "3000 waiting 2500",
        "4000 busy 3500",
        "5000 idle 4500",
    ];
    check(
        "approval",
        "idle",
        &polls,
        "done:4500",
        "blocked:waiting:2500",
    );
}

#[test]
fn the_block_holds_across_polls_and_is_reported_once() {
    let polls = [
        "3000 waiting 2500",
        "4000 waiting 2500",
        "9000 waiting 2500",
    ];
    check(
        "held",
        "busy",
        &polls,
        "blocked:waiting:2500",
        "blocked:waiting:2500",
    );
}

#[test]
fn idle_after_waiting_is_done_at_the_change() {
    let polls = ["3000 waiting 2500", "4000 idle 3500"];
    check("idle", "busy", &polls, "done:3500", "blocked:waiting:2500");
    let polls = ["3000 waiting 2500", "4000 idle -"];
    check(
        "idle, no time",
        "busy",
        &polls,
        "done:4000",
        "blocked:waiting:2500",
    );
}

#[test]
fn busy_after_waiting_without_a_time_is_working() {
    let polls = ["3000 waiting 2500", "4000 busy -"];
    check("busy", "busy", &polls, "working", "blocked:waiting:2500");
}

#[test]
fn a_second_approval_is_a_second_block() {
    let polls = ["3000 waiting 2500", "4000 busy 3500", "5000 waiting 4500"];
    let want = "blocked:waiting:2500 blocked:waiting:4500";
    check("twice", "busy", &polls, "blocked:waiting:4500", want);
}

#[test]
fn a_session_found_waiting_is_blocked_since_its_status_change() {
    check(
        "start",
        "waiting",
        &["3000 waiting 2500"],
        "blocked:waiting:2500",
        "blocked:waiting:2500",
    );
    check(
        "no time",
        "idle",
        &["3000 waiting -"],
        "blocked:waiting:3000",
        "blocked:waiting:3000",
    );
}

#[test]
fn a_block_keeps_the_turn_start_until_the_turn_ends() {
    let (t, _) = run("idle", &["2000 busy 1500", "3000 waiting 2500"]);
    assert_eq!(t.turn_started_ms(), Some(1500));
    let (t, _) = run(
        "idle",
        &["2000 busy 1500", "3000 waiting 2500", "4000 idle 3500"],
    );
    assert_eq!(t.turn_started_ms(), None);
}

#[test]
fn waiting_leaves_an_error_alone() {
    let polls = [
        "2000 idle 1000 | | err=1200:server_error line=1200",
        "3000 waiting 2500",
    ];
    check(
        "error",
        "busy",
        &polls,
        "error:server_error:1200",
        "errored:server_error:1200",
    );
}

#[test]
fn a_session_that_sent_hooks_ignores_waiting_even_after_a_quiet_spell() {
    let polls = [
        "1000 busy - | 1000 UserPromptSubmit",
        "9000 waiting 8000",
        "9500 busy 9200",
    ];
    check("hooked", "busy", &polls, "working", "");
}

#[test]
fn a_wait_the_session_already_showed_does_not_open_again_after_a_plan_limit() {
    let polls = [
        "3000 waiting 2500",
        "4000 waiting 2500 | | quota=3500",
        "100000 waiting 2500",
        "100500 waiting 2500",
    ];
    let (t, out) = run("busy", &polls);
    assert_eq!(out, transitions("blocked:waiting:2500 limit:3500"));
    assert!(!matches!(t.activity(), Activity::Blocked { .. }));
}

#[test]
fn busy_after_waiting_keeps_the_turn_start_and_works() {
    let (t, _) = run(
        "idle",
        &["2000 busy 1500", "3000 waiting 2500", "4000 busy 3500"],
    );
    assert_eq!(t.turn_started_ms(), Some(1500));
    assert_eq!(t.activity(), &Activity::Working);
}

#[test]
fn a_done_session_that_waits_is_blocked_and_a_plan_limit_is_left_alone() {
    let polls = ["2000 busy 1500", "3000 idle 2500", "4000 waiting 3500"];
    let want = "blocked:waiting:3500";
    check("done then waiting", "idle", &polls, want, want);
    let polls = ["2000 idle 1000 | | quota=1500", "3000 waiting 2500"];
    let (t, out) = run("busy", &polls);
    assert_eq!(t.activity(), &activity("limited:1500"));
    assert_eq!(out, transitions("limit:1500"));
}

#[test]
fn a_prompt_hook_arriving_after_the_waiting_block_does_not_notify_twice() {
    let polls = [
        "3000 waiting 2500",
        "4000 waiting 2500 | 3900 PermissionRequest t=Bash i=u1",
    ];
    let (_, out) = run("busy", &polls);
    assert_eq!(out, transitions("blocked:waiting:2500"));
}
