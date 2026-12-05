//! Tests of the known-class labels: what matches, what does not, and that a label changes
//! nothing about the failure.

use super::*;
use crate::run::{Found, Options, Report, hunt, no_pause, replay_broke};
use crate::steps::Ev;
use std::time::Duration;

const NAMES_LOST: &str = "a session has a name the labels cannot be matched to";

fn waits() -> Vec<Step> {
    vec![Step::Wait(200)]
}

#[test]
fn a_backward_jump_with_a_sure_oracle_is_hunt_bug_4() {
    let steps = [Step::Wait(1), Step::Jump(-6)];
    assert_eq!(
        label("rule 6: cells changed", None, &steps),
        Some("hunt-bug-4")
    );
}

#[test]
fn a_resize_failing_rule_4_is_hunt_bug_5() {
    let steps = [Step::Resize(271, 80)];
    assert_eq!(
        label("rule 4: nothing is drawn", None, &steps),
        Some("hunt-bug-5")
    );
}

#[test]
fn a_lost_name_failing_rule_6_is_the_seed_34_class() {
    let steps = [Step::Start { slot: 1, name: 0 }];
    let line = "rule 6: ambient frame";
    assert_eq!(label(line, Some(NAMES_LOST), &steps), Some("seed-34-names"));
    // A sure oracle makes the same steps no such class, and another reason is another class.
    assert_eq!(label(line, None, &steps), None);
    assert_eq!(
        label(line, Some("a vanished session came back"), &steps),
        None
    );
}

#[test]
fn two_sessions_with_one_name_failing_rule_6_is_the_shared_name_class() {
    let steps = [Step::Start { slot: 0, name: 0 }];
    let line = "rule 6: ambient frame";
    let said = Some("two sessions share a name");
    assert_eq!(label(line, said, &steps), Some("seed-34-shared-name"));
    assert_eq!(label(line, None, &steps), None);
}

#[test]
fn the_reason_the_oracle_gave_up_is_printed() {
    let found = Found {
        seed: 1,
        line: "rule 3: x".to_owned(),
        steps: waits(),
        lost: Some("two sessions share a name"),
    };
    assert!(
        found
            .describe()
            .contains("\n  oracle lost: two sessions share a name\n")
    );
}

#[test]
fn a_stray_file_failing_rule_6_with_a_sure_oracle_is_the_sail_in_class() {
    let steps = [Step::Stray {
        n: 4,
        shape: crate::steps::Stray::Oversize,
    }];
    let line = "rule 6: ambient frame";
    assert_eq!(label(line, None, &steps), Some("stray-file-sail-in"));
    assert_eq!(label(line, Some(NAMES_LOST), &steps), None);
}

#[test]
fn another_rule_or_other_steps_are_not_known() {
    let jump = [Step::Jump(-6)];
    assert_eq!(label("rule 3: label", None, &jump), None);
    assert_eq!(label("panic: boom", None, &jump), None);
    assert_eq!(label("rule 6: cells", None, &waits()), None);
    let hook = [Step::Hook {
        slot: 0,
        ev: Ev::Stop,
    }];
    assert_eq!(label("rule 4: blank", None, &hook), None);
}

#[test]
fn a_label_is_printed_but_the_failure_still_counts_and_fails_the_run() {
    let found = Found {
        seed: 7,
        line: "rule 6: cells changed".to_owned(),
        steps: vec![Step::Jump(-3)],
        lost: None,
    };
    let said = found.describe();
    assert_eq!(
        said,
        "seed=7 rule=rule 6 steps=1\n  known: hunt-bug-4\n  rule 6: cells changed\n  1. Jump(-3)\n"
    );
    let plain = Found {
        steps: waits(),
        ..found.clone()
    };
    assert!(!plain.describe().contains("known:"));
    let opts = Options {
        seed: 7,
        cases: Some(1),
        secs: None,
        threads: 1,
        pause: Duration::ZERO,
        stop_first: false,
        shrink: false,
        shrink_secs: 1,
    };
    let check = |seed| {
        Some(Found {
            seed,
            ..found.clone()
        })
    };
    let report: Report = hunt(&opts, &check, &|f, _| f, &no_pause);
    assert_eq!(report.failures.len(), 1);
    assert!(report.lines().contains("known: hunt-bug-4"));
    assert!(report.lines().starts_with("hunt: cases=1 failures=1\n"));
}

#[test]
fn a_replay_that_broke_something_is_told_from_one_that_did_not() {
    assert!(!replay_broke("replay: seed=3 breaks no rule\n"));
    assert!(replay_broke(
        "replay: seed=3 rule=rule 4 steps=1\n  rule 4: x\n"
    ));
}
