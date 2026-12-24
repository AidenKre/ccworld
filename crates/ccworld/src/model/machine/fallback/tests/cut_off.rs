//! A session the plan limit stopped mid-work, once the limit has lifted.

use super::{activity, run, step};
use crate::model::machine::Tracker;
use crate::model::types::Activity;

/// A session with hooks, limited at 1500, the limit lifted at 100 000 ms.
const LIFTED: [&str; 3] = [
    "1000 busy - | 1000 UserPromptSubmit",
    "2000 idle 1600 | | quota=1500",
    "100000 idle 1600",
];

const CUT_OFF: Activity = Activity::CutOff { since_ms: 100_000 };

/// The tracker after the lift and then `polls`.
fn after(polls: &[&str]) -> Tracker {
    let all: Vec<&str> = LIFTED.iter().chain(polls).copied().collect();
    run("busy", &all).0
}

#[test]
fn a_session_the_limit_cut_off_needs_the_person_two_minutes_after_the_lift() {
    let (mut t, _) = run("busy", &LIFTED);
    assert_eq!(step(&mut t, "219999 idle 1600"), Vec::new());
    assert_eq!(t.activity(), &activity("anchored:100000"));
    assert!(!t.activity().needs_attention());
    // No notice of its own: the person chose three kinds.
    assert_eq!(step(&mut t, "220000 idle 1600"), Vec::new());
    assert_eq!(t.activity(), &CUT_OFF);
    assert!(t.activity().needs_attention());
}

#[test]
fn a_session_that_goes_on_is_not_cut_off_or_is_no_longer() {
    for (how, polls) in [
        (
            "a prompt",
            vec!["110000 busy 110000 | 110000 UserPromptSubmit"],
        ),
        ("a status without a hook", vec!["110000 busy 110000"]),
        (
            "a tool result",
            vec!["110000 busy - | 110000 PostToolUse t=Read"],
        ),
    ] {
        let mut t = after(&polls);
        assert_eq!(t.activity(), &Activity::Working, "{how}, waiting");
        step(&mut t, "500000 busy -");
        assert_eq!(t.activity(), &Activity::Working, "{how}, later");
    }
    for poll in [
        "300000 busy 300000",
        "300000 busy - | 300000 UserPromptSubmit",
    ] {
        let t = after(&["220000 idle 1600", poll]);
        assert_eq!(t.activity(), &Activity::Working, "{poll}");
    }
}

#[test]
fn a_busy_status_from_before_the_lift_does_not_count_as_going_on() {
    let t = after(&["220000 busy 90000"]);
    assert_eq!(t.activity(), &CUT_OFF);
}

#[test]
fn a_new_session_or_a_finished_turn_is_never_cut_off() {
    let t = after(&[
        "110000 idle - | 110000 SessionStart s=clear",
        "300000 idle -",
    ]);
    assert_eq!(t.activity(), &activity("anchored:110000"));
    let t = after(&["110000 idle - | 110000 Stop", "300000 idle -"]);
    assert_eq!(t.activity(), &activity("done:110000"));
}

#[test]
fn a_visit_clears_the_mark_before_or_after_it_shows() {
    let t = after(&["visit 110000", "300000 idle 1600"]);
    assert_eq!(t.activity(), &activity("anchored:100000"));
    let t = after(&["220000 idle 1600", "visit 230000", "500000 idle 1600"]);
    assert_eq!(t.activity(), &activity("anchored:230000"));
}

#[test]
fn a_prompt_and_an_error_after_the_mark_take_its_place() {
    // Without hooks only the session file can say that it waits.
    let (t, _) = run(
        "busy",
        &[
            LIFTED[1],
            LIFTED[2],
            "220000 idle 1600",
            "230000 waiting 230000",
        ],
    );
    assert_eq!(t.activity(), &activity("blocked:waiting:230000"));
    let t = after(&[
        "220000 idle 1600",
        "230000 idle - | | err=225000:server_error",
    ]);
    assert_eq!(t.activity(), &activity("error:server_error:225000"));
}

#[test]
fn a_session_without_hooks_is_cut_off_too_until_its_status_turns_busy() {
    let (mut t, _) = run("busy", &LIFTED[1..]);
    step(&mut t, "220000 idle 1600");
    assert_eq!(t.activity(), &CUT_OFF);
    step(&mut t, "230000 busy 230000");
    assert_eq!(t.activity(), &Activity::Working);
}
