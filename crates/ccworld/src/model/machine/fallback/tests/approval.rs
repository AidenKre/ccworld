//! With hooks, the session file going from `waiting` to `busy` after a permission prompt opened
//! means the prompt was approved (R12, owner-delegated default). Questions and plans wait for an
//! answer, not an approval, so only their own result clears them.

use super::{activity, run, transitions};

/// `(start status, polls, final activity, every transition)`.
fn check(name: &str, polls: &[&str], want: &str, want_out: &str) {
    let (t, out) = run("busy", polls);
    assert_eq!(t.activity(), &activity(want), "{name}: activity");
    assert_eq!(out, transitions(want_out), "{name}: transitions");
}

const ASKED: &str = "1100 waiting 990 | 1000 PermissionRequest t=Bash";

#[test]
fn busy_after_waiting_clears_a_permission_block() {
    check(
        "approved",
        &[ASKED, "5000 busy 4000"],
        "working",
        "blocked:Bash:1000",
    );
}

#[test]
fn the_block_holds_while_the_file_still_waits() {
    check(
        "waiting",
        &[ASKED, "5000 waiting 990", "9000 waiting 990"],
        "blocked:Bash:1000",
        "blocked:Bash:1000",
    );
}

#[test]
fn a_busy_status_older_than_the_block_does_not_clear_it() {
    check(
        "busy before since",
        &[ASKED, "5000 busy 900"],
        "blocked:Bash:1000",
        "blocked:Bash:1000",
    );
    check(
        "busy at since",
        &[ASKED, "5000 busy 1000"],
        "blocked:Bash:1000",
        "blocked:Bash:1000",
    );
}

#[test]
fn a_busy_status_with_no_waiting_seen_does_not_clear_it() {
    check(
        "no waiting",
        &[
            "1100 busy 500 | 1000 PermissionRequest t=Bash",
            "5000 busy 4000",
        ],
        "blocked:Bash:1000",
        "blocked:Bash:1000",
    );
}

#[test]
fn a_busy_status_with_no_time_does_not_clear_it() {
    check(
        "no time",
        &[ASKED, "5000 busy -"],
        "blocked:Bash:1000",
        "blocked:Bash:1000",
    );
}

#[test]
fn a_question_or_a_plan_is_never_cleared_by_the_file() {
    check(
        "question",
        &[
            "1100 waiting 990 | 1000 PreToolUse t=AskUserQuestion i=q1",
            "5000 busy 4000",
        ],
        "blocked:question:1000",
        "blocked:question:1000",
    );
    check(
        "plan",
        &[
            "1100 waiting 990 | 1000 PermissionRequest t=ExitPlanMode",
            "5000 busy 4000",
        ],
        "blocked:plan:1000",
        "blocked:plan:1000",
    );
}

const BOTH: &str =
    "1100 waiting 990 | 900 PreToolUse t=AskUserQuestion i=q1, 1000 PermissionRequest t=Bash";

#[test]
fn a_flip_behind_an_open_question_clears_no_permission_beside_it() {
    // The `waiting` was the question's, which no flip answers: the permission still waits.
    check(
        "both",
        &[BOTH, "5000 busy 4000"],
        "blocked:question:900",
        "blocked:question:900",
    );
    check(
        "answered",
        &[
            BOTH,
            "5000 busy 4000",
            "6000 busy 4000 | 5500 PostToolUse t=AskUserQuestion i=q1",
        ],
        "blocked:Bash:1000",
        "blocked:question:900",
    );
}

#[test]
fn a_busy_status_spends_the_waiting_even_when_it_clears_nothing() {
    check(
        "spent",
        &[
            BOTH,
            "5000 busy 4000",
            "6000 busy 4000 | 5500 PostToolUse t=AskUserQuestion i=q1",
            "8000 busy 7000",
        ],
        "blocked:Bash:1000",
        "blocked:question:900",
    );
    check(
        "its own flip",
        &[
            BOTH,
            "5000 busy 4000",
            "6000 busy 4000 | 5500 PostToolUse t=AskUserQuestion i=q1",
            "7000 waiting 6500",
            "8000 busy 7500",
        ],
        "working",
        "blocked:question:900",
    );
}

#[test]
fn a_busy_status_older_than_the_waiting_leaves_the_block() {
    check(
        "busy before waiting",
        &[
            "3100 waiting 3000 | 1000 PermissionRequest t=Bash",
            "5000 busy 2000",
        ],
        "blocked:Bash:1000",
        "blocked:Bash:1000",
    );
}

#[test]
fn a_busy_status_as_old_as_the_waiting_clears_the_block() {
    check(
        "same time",
        &[
            "2100 waiting 2000 | 1000 PermissionRequest t=Bash",
            "5000 busy 2000",
        ],
        "working",
        "blocked:Bash:1000",
    );
}

#[test]
fn one_waiting_to_busy_clears_only_the_earliest_permission() {
    let both = "1100 waiting 990 | 1000 PermissionRequest t=Bash, 1010 PermissionRequest t=Edit";
    check(
        "one flip",
        &[both, "5000 busy 4000"],
        "blocked:Edit:1010",
        "blocked:Bash:1000",
    );
    // The file went back to `waiting` for the second dialog, and its own approval ends it.
    check(
        "two flips",
        &[
            both,
            "5000 busy 4000",
            "6000 waiting 5500",
            "7000 busy 6500",
        ],
        "working",
        "blocked:Bash:1000",
    );
    check(
        "no second flip",
        &[both, "5000 busy 4000", "9000 busy 4000"],
        "blocked:Edit:1010",
        "blocked:Bash:1000",
    );
}

#[test]
fn a_later_permission_request_blocks_again() {
    check(
        "again",
        &[
            ASKED,
            "5000 busy 4000",
            "7000 waiting 6900 | 6950 PermissionRequest t=Read",
        ],
        "blocked:Read:6950",
        "blocked:Bash:1000 blocked:Read:6950",
    );
}

#[test]
fn two_prompts_in_a_row_do_not_flap() {
    check(
        "stale busy",
        &[
            ASKED,
            "5000 busy 4000",
            // The second prompt's hook is read before the file turns `waiting`: the old busy
            // status predates it and must not clear it.
            "7000 busy 4000 | 6950 PermissionRequest t=Read",
            "7500 busy 4000",
        ],
        "blocked:Read:6950",
        "blocked:Bash:1000 blocked:Read:6950",
    );
    check(
        "a spent waiting",
        &[
            ASKED,
            "5000 busy 4000",
            "7000 busy 8000 | 6950 PermissionRequest t=Read",
        ],
        "blocked:Read:6950",
        "blocked:Bash:1000 blocked:Read:6950",
    );
    check(
        "second approval",
        &[
            ASKED,
            "5000 busy 4000",
            "7000 waiting 6900 | 6950 PermissionRequest t=Read",
            "9000 busy 8000",
        ],
        "working",
        "blocked:Bash:1000 blocked:Read:6950",
    );
}

#[test]
fn a_prompt_line_that_lands_after_its_approval_does_not_reopen_it() {
    check(
        "late line",
        &[
            ASKED,
            "5000 busy 4000",
            "5500 busy 4000 | 1000 PermissionRequest t=Bash",
        ],
        "working",
        "blocked:Bash:1000",
    );
}
