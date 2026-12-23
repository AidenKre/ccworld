//! Each API error is applied once, and counts as past once the session rested after it.

use super::{activity, file, limit, run, status, step, transitions};
use crate::model::machine::Tracker;

/// `(polls, final activity, every transition, plan limit active)`.
fn check(name: &str, polls: &[&str], want: &str, want_out: &str, limited: bool) {
    let (t, out) = run("busy", polls);
    assert_eq!(t.activity(), &activity(want), "{name}: activity");
    assert_eq!(out, transitions(want_out), "{name}: transitions");
    assert_eq!(
        t.plan_limit(),
        limited.then(limit).as_ref(),
        "{name}: limit"
    );
}

#[test]
fn a_short_turn_after_an_error_ends_done_with_one_errored() {
    // The fleet passes the last facts every poll, while the transcript refreshes at 1 Hz.
    let polls = [
        "1500 idle 1000 | | err=1200:server_error line=1200",
        "2000 busy 1300 | | err=1200:server_error line=1200",
        "2200 idle 2100 | | err=1200:server_error line=1200",
        "2400 idle 2100 | | err=1200:server_error line=1200",
        "2600 idle 2100 | | err=1200:server_error line=1200",
        "90000 idle 2100 | | err=1200:server_error line=1200",
    ];
    check(
        "repro",
        &polls,
        "done:2100",
        "errored:server_error:1200",
        false,
    );
}

#[test]
fn the_same_error_fed_again_changes_nothing() {
    let polls = [
        "2000 busy - | | err=1000:server_error line=1000",
        "3000 busy 2500",
        "4000 busy 2500 | | err=1000:server_error line=1000",
        "5000 busy 2500 | | err=1000:server_error line=3000",
    ];
    check(
        "server",
        &polls,
        "working",
        "errored:server_error:1000",
        false,
    );
}

#[test]
fn a_quota_fed_again_after_a_turn_is_not_limited_again() {
    let polls = [
        "2000 idle 1600 | | quota=1500",
        "3000 busy 2500 | | quota=1500",
        "4000 idle 3500 | | quota=1500",
        "5000 idle 3500 | | quota=1500",
    ];
    check("quota", &polls, "done:3500", "limit:1500", true);
}

#[test]
fn a_plain_rate_limit_fed_again_does_not_wait_again() {
    let polls = [
        "2000 busy - | | err=1000:rate_limit line=1000",
        "61000 busy -",
        "62000 busy 61500",
        "63000 busy 61500 | | err=1000:rate_limit line=1000",
        "64000 idle 63500 | | err=1000:rate_limit line=1000",
        "200000 idle 63500 | | err=1000:rate_limit line=1000",
    ];
    check(
        "rate",
        &polls,
        "done:63500",
        "errored:rate_limit:1000",
        false,
    );
}

#[test]
fn an_error_held_back_by_an_open_prompt_applies_once_it_closes() {
    // The error is newer than the result that closes the prompt, which lands a poll later.
    let polls = [
        "2200 busy - | 1000 PermissionRequest t=Bash i=u1 | err=2100:server_error line=2100",
        "3000 busy - | 2000 PostToolUse t=Bash i=u1 | err=2100:server_error line=2100",
    ];
    check(
        "blocked",
        &polls,
        "error:server_error:2100",
        "blocked:Bash:1000 errored:server_error:2100",
        false,
    );
}

#[test]
fn an_error_older_than_the_result_that_closes_its_prompt_is_stale() {
    // Owner decision 2026-12-07 (hunt seed 850370): in time order the session worked on.
    let polls = [
        "1000 busy - | 1000 PermissionRequest t=Bash i=u1 | err=900:server_error line=900",
        "2000 busy - | 2000 PostToolUse t=Bash i=u1 | err=900:server_error line=900",
    ];
    check("blocked", &polls, "working", "blocked:Bash:1000", false);
}

#[test]
fn an_older_error_after_a_newer_one_is_not_applied() {
    let polls = [
        "2000 busy - | | err=1500:server_error line=1500",
        "3000 busy 2500",
        "4000 busy 2500 | | err=1000:server_error line=1000",
    ];
    check(
        "older",
        &polls,
        "working",
        "errored:server_error:1500",
        false,
    );
}

#[test]
fn a_newer_error_after_one_applied_is_applied() {
    let polls = [
        "2000 busy - | | err=1000:server_error line=1000",
        "3000 busy 2500",
        "4000 busy 2500 | | err=3000:overloaded line=3000",
    ];
    check(
        "newer",
        &polls,
        "error:overloaded:3000",
        "errored:server_error:1000 errored:overloaded:3000",
        false,
    );
}

#[test]
fn a_hooked_done_newer_than_an_error_makes_it_past() {
    let polls = [
        "2000 busy - | 1000 UserPromptSubmit, 2000 Stop",
        "3000 idle 2000 | | err=1500:server_error line=1500",
    ];
    check("done", &polls, "done:2000", "", false);
}

#[test]
fn a_done_at_the_errors_own_time_leaves_it_current() {
    let polls = [
        "2000 busy - | 1000 UserPromptSubmit, 2000 Stop",
        "3000 idle 2000 | | err=2000:server_error line=2000",
    ];
    check(
        "same",
        &polls,
        "error:server_error:2000",
        "errored:server_error:2000",
        false,
    );
}

#[test]
fn an_anchored_state_newer_than_an_error_makes_it_past() {
    let polls = [
        "2000 busy - | 1000 UserPromptSubmit, 2000 Stop",
        "visit 3000",
        "4000 idle 2000 | | err=2500:server_error line=2500",
    ];
    check("anchored", &polls, "anchored:3000", "", false);
}

#[test]
fn an_anchored_state_leaves_a_plan_limit_in_force() {
    // A plan limit holds until its reset however long the session sat idle.
    let polls = [
        "2000 busy - | 1000 UserPromptSubmit, 2000 Stop",
        "visit 3000",
        "4000 idle 2000 | | quota=2500",
    ];
    check("quota", &polls, "limited:2500", "limit:2500", true);
}

#[test]
fn an_old_plain_rate_limit_gives_no_errored_for_a_busy_session_at_startup() {
    let polls = [
        "100000 busy 8000 | | err=5000:rate_limit line=5000",
        "200000 busy 8000 | | err=5000:rate_limit line=5000",
    ];
    check("busy", &polls, "working", "", false);
}

#[test]
fn a_busy_session_at_startup_keeps_a_rate_limit_from_its_own_turn() {
    let polls = [
        "6000 busy 4000 | | err=5000:rate_limit line=5000",
        "65000 busy 4000",
    ];
    check(
        "own turn",
        &polls,
        "error:rate_limit:5000",
        "errored:rate_limit:5000",
        false,
    );
}

#[test]
fn an_old_plain_rate_limit_gives_no_errored_for_an_idle_session_at_startup() {
    let mut t = Tracker::new(&file(status("idle"), Some(4000)), 70_000);
    let mut out = step(&mut t, "70000 idle 4000 | | err=5000:rate_limit line=5000");
    out.extend(step(
        &mut t,
        "200000 idle 4000 | | err=5000:rate_limit line=6000",
    ));
    assert_eq!(t.activity(), &activity("anchored:70000"));
    assert_eq!(out, transitions(""));
}

#[test]
fn a_rate_limit_without_its_prompt_line_does_not_turn_a_hooked_done_into_error() {
    let polls = [
        "2000 busy - | 1000 StopFailure e=rate_limit | err=1000:rate_limit line=1000",
        "61000 busy -",
        "70000 busy - | 70000 UserPromptSubmit",
        "80000 idle 80000 | 80000 Stop | err=1000:rate_limit line=80000",
        "200000 idle 80000 | | err=1000:rate_limit line=90000",
    ];
    check(
        "seen",
        &polls,
        "done:80000",
        "errored:rate_limit:1000",
        false,
    );
}

#[test]
fn a_replayed_rate_limit_before_a_hooked_turn_is_past() {
    let polls = [
        "80000 idle 80000 | 1000 StopFailure e=rate_limit, 70000 UserPromptSubmit, 80000 Stop | err=1000:rate_limit line=80000",
        "200000 idle 80000 | | err=1000:rate_limit line=90000",
    ];
    check("replay", &polls, "done:80000", "", false);
}

#[test]
fn a_quota_found_past_stays_past_once_the_session_anchors() {
    let polls = [
        "1000 busy - | 1000 UserPromptSubmit | quota=500",
        "2000 busy - | 2000 Stop | quota=500",
        "visit 3000",
        "4000 idle - | | quota=500",
    ];
    check("past quota", &polls, "anchored:3000", "", false);
}

#[test]
fn an_anchored_state_at_the_errors_own_time_leaves_it_current() {
    let mut t = Tracker::new(&file(status("idle"), Some(4000)), 5000);
    let out = step(&mut t, "6000 idle 4000 | | err=5000:server_error line=5000");
    assert_eq!(t.activity(), &activity("error:server_error:5000"));
    assert_eq!(out, transitions("errored:server_error:5000"));
}

#[test]
fn without_hooks_an_idle_read_before_its_server_error_still_errs() {
    // The failed turn's own idle status lands a poll before the transcript line.
    let polls = [
        "5100 idle 5008",
        "6000 idle 5008 | | err=5000:server_error end=5008 line=5008",
    ];
    check(
        "lag",
        &polls,
        "error:server_error:5000",
        "errored:server_error:5000",
        false,
    );
}

#[test]
fn without_hooks_an_idle_read_before_its_quota_is_still_limited() {
    let polls = [
        "5100 idle 5008",
        "6000 idle 5008 | | quota=5000 end=5008 line=5008",
    ];
    check("lag quota", &polls, "limited:5000", "limit:5000", true);
}

#[test]
fn without_hooks_a_server_error_just_before_startup_errs() {
    let mut t = Tracker::new(&file(status("idle"), Some(5008)), 7000);
    let out = step(
        &mut t,
        "7000 idle 5008 | | err=5000:server_error end=5008 line=5008",
    );
    assert_eq!(t.activity(), &activity("error:server_error:5000"));
    assert_eq!(out, transitions("errored:server_error:5000"));
}

#[test]
fn a_plain_rate_limit_at_the_startup_time_still_errs() {
    let mut t = Tracker::new(&file(status("idle"), Some(4000)), 5000);
    let mut out = step(&mut t, "5000 idle 4000 | | err=5000:rate_limit line=5000");
    out.extend(step(&mut t, "65000 idle 4000"));
    assert_eq!(t.activity(), &activity("error:rate_limit:5000"));
    assert_eq!(out, transitions("errored:rate_limit:5000"));
}

#[test]
fn a_hooked_quota_stays_limited_after_a_stop_without_a_prompt() {
    let polls = [
        "5000 busy - | 5000 StopFailure e=rate_limit",
        "5100 idle 5008 | | quota=5000 end=5008 line=5008",
        "6000 idle 5008 | 6000 Stop | quota=5000 end=5008 line=5008",
        "7000 idle 5008 | | quota=5000 end=5008 line=5008",
    ];
    check("stop after", &polls, "limited:5000", "limit:5000", true);
}

#[test]
fn a_hooked_rate_limit_over_an_open_subagent_prompt_errs_after_its_minute() {
    let polls = [
        "1000 busy - | 100 PermissionRequest t=Bash a=a1, 300 StopFailure e=rate_limit",
        "61000 busy -",
    ];
    check(
        "open prompt",
        &polls,
        "error:rate_limit:300",
        "blocked:Bash:100 errored:rate_limit:300",
        false,
    );
}

#[test]
fn a_transcript_record_of_a_hooked_rate_limit_still_clears_the_open_prompt() {
    let polls = [
        "1000 busy - | 100 PermissionRequest t=Bash a=a1, 300 StopFailure e=rate_limit",
        "2000 busy - | | err=300:rate_limit line=300",
        "61000 busy - | | err=300:rate_limit line=300",
        "62000 busy - | | err=300:rate_limit line=300",
    ];
    check(
        "open prompt, recorded",
        &polls,
        "error:rate_limit:300",
        "blocked:Bash:100 errored:rate_limit:300",
        false,
    );
}

#[test]
fn a_hooked_quota_seen_after_its_stop_is_limited() {
    let polls = [
        "5000 busy - | 5000 StopFailure e=rate_limit",
        "6000 idle 5008 | 6000 Stop",
        "6500 idle 5008 | | quota=5000 end=5008 line=5008",
    ];
    check("stop first", &polls, "limited:5000", "limit:5000", true);
}

#[test]
fn a_failure_on_a_plan_limited_session_gives_no_errored() {
    let polls = [
        "2000 idle 1600 | | quota=1500",
        "3000 idle 1600 | 3000 StopFailure e=unknown | quota=1500",
        "3100 idle 1600 | 3100 StopFailure e=unknown | quota=1500",
    ];
    check("failure", &polls, "limited:1500", "limit:1500", true);
}

#[test]
fn a_failure_after_the_plan_limit_lifted_is_an_error_again() {
    let polls = [
        "2000 idle 1600 | | quota=1500",
        "100000 idle 1600",
        "100100 idle 1600 | 100100 StopFailure e=unknown",
    ];
    check(
        "lifted",
        &polls,
        "error:unknown:100100",
        "limit:1500 errored:unknown:100100",
        false,
    );
}

#[test]
fn a_failure_after_a_new_turn_under_a_held_plan_limit_is_an_error() {
    let polls = [
        "2000 idle 1600 | | quota=1500",
        "3000 busy 2500 | 2500 UserPromptSubmit | quota=1500",
        "4000 busy 2500 | 4000 StopFailure e=authentication_failed | quota=1500",
    ];
    check(
        "new turn",
        &polls,
        "error:authentication_failed:4000",
        "limit:1500 errored:authentication_failed:4000",
        true,
    );
}

#[test]
fn a_failure_after_a_new_turn_closes_the_open_prompt() {
    let polls = [
        "2000 idle 1600 | | quota=1500",
        "3000 busy 2500 | 2500 UserPromptSubmit | quota=1500",
        "3500 busy 2500 | 3500 PermissionRequest t=Bash i=u1 | quota=1500",
        "4000 busy 2500 | 4000 StopFailure e=authentication_failed | quota=1500",
    ];
    let (t, _) = run("busy", &polls);
    assert_eq!(t.activity(), &activity("error:authentication_failed:4000"));
    assert!(!t.has_block(&None));
}

#[test]
fn a_stop_after_a_new_turn_under_a_held_plan_limit_is_done() {
    let polls = [
        "2000 idle 1600 | | quota=1500",
        "3000 busy 2500 | 2500 UserPromptSubmit | quota=1500",
        "4000 idle 3900 | 4000 Stop | quota=1500",
    ];
    check("stop", &polls, "done:4000", "limit:1500", true);
}

#[test]
fn an_error_older_than_a_work_event_of_the_main_agent_read_with_it_is_stale() {
    // Hunt seed 850370: the line is read in the same poll as an event that shows the session
    // working after it, so in time order the session worked on (R16).
    for event in [
        "PreCompact",
        "SessionStart s=compact",
        "SubagentStart a=g1",
        "PostToolUse t=Bash i=u1",
        "PostToolUseFailure t=Bash i=u1",
    ] {
        let poll = format!("3000 idle 100 | 2000 {event} | err=1500:server_error line=1500");
        let (t, out) = run("idle", &[poll.as_str()]);
        assert_eq!(t.activity(), &activity("working"), "{event}");
        assert_eq!(out, transitions(""), "{event}");
    }
}

#[test]
fn a_subagent_result_newer_than_an_error_does_not_make_it_stale() {
    let poll =
        "3000 idle 100 | 2000 PostToolUse t=Bash i=u1 a=g1 | err=1500:server_error line=1500";
    let (t, out) = run("idle", &[poll]);
    assert_eq!(t.activity(), &activity("error:server_error:1500"));
    assert_eq!(out, transitions("errored:server_error:1500"));
}

#[test]
fn an_error_newer_than_a_work_event_still_shows() {
    for event in ["PreCompact", "PostToolUse t=Bash i=u1"] {
        let poll = format!("3000 idle 100 | 1000 {event} | err=1500:server_error line=1500");
        let (t, out) = run("idle", &[poll.as_str()]);
        assert_eq!(
            t.activity(),
            &activity("error:server_error:1500"),
            "{event}"
        );
        assert_eq!(out, transitions("errored:server_error:1500"), "{event}");
    }
}

#[test]
fn a_plan_limit_is_put_back_over_a_work_event_newer_than_it() {
    let poll = "3000 idle 100 | 2000 PreCompact | quota=1500";
    let (t, out) = run("idle", &[poll]);
    assert_eq!(t.activity(), &activity("limited:1500"));
    assert_eq!(out, transitions("limit:1500"));
}
