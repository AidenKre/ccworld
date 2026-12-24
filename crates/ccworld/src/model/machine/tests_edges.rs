//! Adversarial tests of the hook rules (spec R12): repeats, agents told apart by `agent_id`,
//! unicode and extreme timestamps, and hook lines that land a poll after a newer one.

use super::tests::{BUSY, Q, W, blk, blocked, done, perm, run_polls};
use super::tests_ended::agents_out;
use crate::model::types::{Activity, BlockReason, Transition};

const IDLE: bool = false;

/// The activity and the last poll's transitions after each poll's events.
fn after(busy: bool, polls: &[&[&str]]) -> (Activity, Vec<Transition>) {
    let (t, out) = run_polls(busy, polls);
    (t.activity().clone(), out)
}

#[test]
fn a_repeated_prompt_keeps_its_since_and_announces_nothing() {
    let bash = "100 PermissionRequest t=Bash d=ls";
    let again = "200 PermissionRequest t=Bash d=ls";
    assert_eq!(
        after(BUSY, &[&[bash], &[again]]),
        (blocked(perm("Bash"), 100), vec![])
    );
    let ask = "100 PreToolUse t=Ask i=q1 d=x";
    assert_eq!(
        after(BUSY, &[&[ask], &["300 PreToolUse t=Ask i=q1 d=x"]]),
        (blocked(Q, 100), vec![])
    );
    let notice = "100 Notification n=permission_prompt";
    assert_eq!(
        after(
            BUSY,
            &[&[notice], &["900 Notification n=permission_prompt"]]
        ),
        (blocked(perm("permission"), 100), vec![])
    );
}

#[test]
fn a_notice_while_a_subagent_waits_leaves_nothing_behind_once_it_is_answered() {
    let polls: &[&[&str]] = &[
        &["100 PermissionRequest t=Bash d=ls a=a1"],
        &["6100 Notification n=permission_prompt"],
        &["7000 PostToolUse t=Bash d=ls a=a1"],
    ];
    assert_eq!(after(BUSY, polls), (W, vec![]));
}

#[test]
fn a_result_of_another_agent_with_the_same_id_does_not_clear() {
    let rows: &[(&[&str], Activity)] = &[
        (
            &[
                "100 PreToolUse t=Ask i=q1 a=a1",
                "150 PostToolUse t=Ask i=q1",
            ],
            blocked(Q, 100),
        ),
        (
            &[
                "100 PreToolUse t=Ask i=q1",
                "150 PostToolUse t=Ask i=q1 a=a1",
            ],
            blocked(Q, 100),
        ),
        (
            &[
                "100 PreToolUse t=Plan i=p1 a=a1",
                "150 PostToolUse t=Plan i=p1 a=a2",
            ],
            blocked(BlockReason::Plan, 100),
        ),
        (
            &[
                "100 PreToolUse t=Plan i=p1 a=a1",
                "150 PostToolUseFailure t=Plan i=p1 a=a1",
            ],
            W,
        ),
    ];
    for (events, want) in rows {
        assert_eq!(&after(BUSY, &[events]).0, want, "{events:?}");
    }
}

#[test]
fn a_plan_prompt_seen_twice_clears_on_its_own_failure() {
    let events = [
        "100 PreToolUse t=Plan i=p1",
        "105 PermissionRequest t=Plan",
        "200 PostToolUseFailure t=Plan i=p1",
    ];
    assert_eq!(
        after(BUSY, &[&events]),
        (W, vec![blk(BlockReason::Plan, 100)])
    );
}

#[test]
fn unicode_details_and_agents_must_match_exactly() {
    let block = "100 PermissionRequest t=Bash d=échö→🚢 a=агент";
    let rows: &[(&str, bool)] = &[
        ("150 PostToolUse t=Bash d=échö→🚢 a=агент", true),
        ("150 PostToolUse t=Bash d=echo→🚢 a=агент", false),
        // A Latin `a` in place of the Cyrillic one names another agent.
        ("150 PostToolUse t=Bash d=échö→🚢 a=\u{61}гент", false),
        ("150 PostToolUse t=Bash d=échö→🚢", false),
        // The decomposed form of the same accents is other bytes, so another call.
        ("150 PostToolUse t=Bash d=e\u{301}chö→🚢 a=агент", false),
    ];
    for (result, clears) in rows {
        let want = if *clears {
            W
        } else {
            blocked(perm("Bash"), 100)
        };
        assert_eq!(after(BUSY, &[&[block, result]]).0, want, "{result}");
    }
}

#[test]
fn timestamps_at_the_ends_of_the_range_still_block_and_clear() {
    let max = u64::MAX;
    let open = format!("{max} PermissionRequest t=Bash d=x");
    let close = format!("{max} PostToolUse t=Bash d=x");
    let (activity, out) = after(BUSY, &[&[&open]]);
    assert_eq!(
        (activity, out),
        (blocked(perm("Bash"), max), vec![blk(perm("Bash"), max)])
    );
    assert_eq!(after(BUSY, &[&[&open, &close]]).0, W);
    assert_eq!(
        after(BUSY, &[&[&open], &[&format!("{max} Stop")]]).0,
        done(max)
    );
    let zero = ["0 PermissionRequest t=Bash d=x", "0 UserPromptSubmit"];
    assert_eq!(after(BUSY, &[&zero]).0, W);
    assert_eq!(
        after(
            BUSY,
            &[&["0 PreToolUse t=Ask i=q"], &["0 PostToolUse t=Ask i=q"]]
        )
        .0,
        W
    );
}

#[test]
fn a_thousand_parallel_prompts_show_the_oldest_until_the_last_is_answered() {
    let opens: Vec<String> = (0..1000)
        .map(|i| format!("{} PermissionRequest t=Bash d=c{i}", 1000 + i))
        .collect();
    let answers: Vec<String> = (1..1000)
        .rev()
        .map(|i| format!("{} PostToolUse t=Bash d=c{i}", 5000 + i))
        .collect();
    let opens: Vec<&str> = opens.iter().map(String::as_str).collect();
    let answers: Vec<&str> = answers.iter().map(String::as_str).collect();
    let (t, out) = run_polls(BUSY, &[&opens, &answers]);
    assert_eq!(t.activity(), &blocked(perm("Bash"), 1000));
    assert_eq!(t.doing(), Some("Bash: c0"));
    assert_eq!(out, vec![]);
    let (t, _) = run_polls(BUSY, &[&opens, &answers, &["9000 PostToolUse t=Bash d=c0"]]);
    assert_eq!(t.activity(), &W);
}

#[test]
fn a_permission_notice_opens_from_any_resting_state() {
    let notice = "500 Notification n=permission_prompt";
    for first in [
        "300 Stop",
        "300 StopFailure e=boom",
        "300 SessionStart s=startup",
    ] {
        let (activity, out) = after(BUSY, &[&[first], &[notice]]);
        assert_eq!(activity, blocked(perm("permission"), 500), "{first}");
        assert_eq!(out, vec![blk(perm("permission"), 500)], "{first}");
    }
}

#[test]
fn idle_prompt_ends_only_a_working_turn() {
    let idle = "900 Notification n=idle_prompt";
    assert_eq!(after(BUSY, &[&["300 Stop"], &[idle]]).0, done(300));
    let err = Activity::Error {
        message: "boom".to_owned(),
        since_ms: 300,
    };
    assert_eq!(after(BUSY, &[&["300 StopFailure e=boom"], &[idle]]).0, err);
    assert_eq!(
        after(IDLE, &[&["300 SessionStart s=resume"], &[idle]]).0,
        Activity::Anchored { since_ms: 300 }
    );
}

#[test]
fn a_session_start_without_a_source_rests() {
    assert_eq!(
        after(BUSY, &[&["300 SessionStart"]]).0,
        Activity::Anchored { since_ms: 300 }
    );
    assert_eq!(after(IDLE, &[&["300 SessionStart s=compact"]]).0, W);
}

#[test]
fn stop_with_background_tasks_keeps_only_subagent_prompts() {
    let events = [
        "100 PermissionRequest t=Bash d=main",
        "110 PermissionRequest t=Edit d=f a=a1",
        "300 Stop bg=3",
    ];
    let (t, _) = run_polls(BUSY, &[&events]);
    assert_eq!(t.activity(), &blocked(perm("Edit"), 110));
    assert_eq!(t.doing(), Some("Edit: f"));
    let (t, _) = run_polls(BUSY, &[&events, &["400 PostToolUse t=Edit d=f a=a1"]]);
    assert_eq!(t.activity(), &agents_out(300, 3));
}
