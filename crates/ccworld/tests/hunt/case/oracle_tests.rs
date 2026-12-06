//! Tests of runs that pin what the oracle says against the app: an open question beside
//! another tool's result, and the plan limit's one notice (R50).

use super::tests::started_and_idle;
use super::*;
use crate::steps::Line;

#[test]
fn a_result_of_another_tool_leaves_an_open_question_open() {
    let mut case = started_and_idle();
    for ev in [Ev::Prompt, Ev::Question, Ev::ResolveB] {
        case.apply(&Step::Hook { slot: 0, ev }).unwrap();
    }
    case.apply(&Step::Wait(3_000)).unwrap();
    // R12, decision 10: the question clears on its own call's result only.
    assert!(case.term.screen.find("asks").is_some());
    case.apply(&Step::Hook {
        slot: 0,
        ev: Ev::Resolve,
    })
    .unwrap();
    case.apply(&Step::Wait(3_000)).unwrap();
    assert!(case.term.screen.find("asks").is_none());
}

/// R50: one plan-limit notice in total per reset time, however many sessions hit it. Two
/// sessions limited by the same reset send one, and a run that does so breaks no rule.
#[test]
fn two_sessions_limited_by_one_reset_send_one_notice() {
    let limit = |slot| Step::Transcript {
        slot,
        line: Line::Limit,
    };
    let steps = [
        Step::Start { slot: 0, name: 0 },
        Step::Start { slot: 1, name: 1 },
        Step::Wait(8_000),
        limit(0),
        limit(1),
        Step::Wait(4_000),
    ];
    assert_eq!(run_case(&steps), None);
}

/// Rule 8 is not vacuous in a run: the screen a run leaves is judged after the terminal is
/// given back, and without that it still holds the alternate screen.
#[test]
fn a_terminal_not_given_back_breaks_rule_8_and_one_given_back_does_not() {
    let mut case = started_and_idle();
    let writes = case.term.writes[case.fed..].to_vec();
    let err = case
        .watch
        .finish(&writes)
        .expect_err("still on the alternate screen");
    assert!(err.starts_with("rule 8: the alternate screen"), "{err}");
    let mut case = started_and_idle();
    assert_eq!(case.finish(), Ok(()));
}
