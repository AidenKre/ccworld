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

fn hook_step(ev: Ev) -> Step {
    Step::Hook { slot: 0, ev }
}

/// Runs `steps` in a real case, then writes `count` identical notices to its terminal as if
/// the app had sent them, and says what the next tick's rules said. The first of them is
/// covered by the first entry, so a run of n entries allows n notices that are the same.
fn rule_5_after(steps: &[Step], count: usize) -> Result<(), String> {
    let mut case = Case::new();
    case.tick(start())?;
    for step in steps {
        case.apply(step)?;
    }
    for i in 0..count {
        let n = ccworld_term::Notification {
            id: format!("ccw-{i}"),
            title: "harbour finished".to_string(),
            body: "turn done".to_string(),
        };
        case.term
            .writes
            .push(ccworld_term::notify::notification_bytes(&n).unwrap());
    }
    case.tick(case.now + TICK_MS)
}

#[test]
fn a_second_request_on_a_blocked_session_is_no_new_event_for_rule_5() {
    let once = [
        Step::Start { slot: 0, name: 0 },
        hook_step(Ev::Prompt),
        hook_step(Ev::Permission),
    ];
    let twice = [once.as_slice(), &[hook_step(Ev::Permission)]].concat();
    // One entry covers one notice; a second request on the blocked session
    // adds no entry, so a second identical notice for it is a repeat.
    assert_eq!(rule_5_after(&twice, 1), Ok(()));
    let err = rule_5_after(&twice, 3).expect_err("a second request is not a new event");
    assert!(err.starts_with("rule 5"), "{err}");
    // A real second block is one.
    let again = [
        once.as_slice(),
        &[hook_step(Ev::Resolve), hook_step(Ev::Permission)],
    ]
    .concat();
    assert_eq!(rule_5_after(&again, 2), Ok(()));
}

#[test]
fn a_finished_turn_sends_no_notice_so_it_allows_no_repeat() {
    // R50: only Blocked and Error notify, so a second turn's end is no event.
    let turns = [
        Step::Start { slot: 0, name: 0 },
        hook_step(Ev::Prompt),
        hook_step(Ev::Stop),
        hook_step(Ev::Prompt),
        hook_step(Ev::Stop),
    ];
    assert_eq!(rule_5_after(&turns, 1), Ok(()));
    let err = rule_5_after(&turns, 2).expect_err("a finished turn is no event");
    assert!(err.starts_with("rule 5"), "{err}");
}

#[test]
fn a_lost_oracle_counts_each_step_that_can_notify() {
    let steps = [
        Step::Start { slot: 0, name: 0 },
        Step::Dir(DirMode::ReadOnly),
        hook_step(Ev::Stop),
        hook_step(Ev::Stop),
    ];
    assert_eq!(rule_5_after(&steps, 3), Ok(()));
    let err = rule_5_after(&steps, 4).expect_err("two steps allow two repeats");
    assert!(err.starts_with("rule 5"), "{err}");
}

#[test]
fn a_notice_repeated_across_a_resize_still_breaks_rule_5() {
    let notice = ccworld_term::notify::notification_bytes(&ccworld_term::Notification {
        id: "ccw-1".to_string(),
        title: "harbour needs you".to_string(),
        body: "question waiting".to_string(),
    })
    .unwrap();
    let mut case = Case::new();
    case.tick(start()).unwrap();
    case.term.writes.push(notice.clone());
    case.tick(start() + 200).unwrap();
    case.apply(&Step::Resize(60, 20)).unwrap();
    case.term.writes.push(notice);
    let err = case.tick(start() + 400).unwrap_err();
    assert!(err.starts_with("rule 5:"), "{err}");
}
