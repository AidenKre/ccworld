//! Tests of a window that is too small for the picture and then grows, while sessions start and
//! change state in it.

use super::*;
use crate::rules::State;

/// One ship, started and blocked in a window of `cols` x `rows`, left there for 14 s, then the
/// window grows to the full picture.
fn blocked_in(cols: u16, rows: u16) -> Vec<Step> {
    vec![
        Step::Resize(cols, rows),
        Step::Start { slot: 0, name: 0 },
        Step::Wait(1_000),
        Step::Hook {
            slot: 0,
            ev: Ev::Prompt,
        },
        Step::Wait(1_000),
        Step::Hook {
            slot: 0,
            ev: Ev::Permission,
        },
        Step::Wait(11_000),
        Step::Resize(136, 40),
        Step::Wait(3_000),
    ]
}

#[test]
fn a_ship_first_seen_in_a_window_too_small_is_given_time_to_sail_in() {
    assert_eq!(run_case(&blocked_in(60, 20)), None);
}

#[test]
fn a_ship_blocked_in_a_full_window_keeps_its_label_across_a_resize() {
    let mut steps = blocked_in(136, 40);
    steps.insert(7, Step::Resize(60, 20));
    steps.insert(8, Step::Wait(1_000));
    assert_eq!(run_case(&steps), None);
}

#[test]
fn a_ship_that_sailed_in_after_the_window_grew_is_judged_again_in_ten_seconds() {
    let mut case = Case::new();
    case.tick(start()).unwrap();
    for step in blocked_in(60, 20) {
        case.apply(&step).unwrap();
    }
    case.apply(&Step::Wait(10_000)).unwrap();
    let known = case.oracle.known().expect("the oracle speaks");
    assert!(known.iter().any(|k| k.firm() && k.state == State::Blocked));
}

/// Hunt seed 881578, shrunk: a session that starts just before the window turns too small is
/// found by the app while nothing is drawn, so its ship sails in, with no label yet, only once
/// the window grows back.
#[test]
fn a_ship_found_while_the_window_was_too_small_is_given_time_to_sail_in() {
    let steps = [
        Step::Start { slot: 3, name: 9 },
        Step::Wait(600),
        Step::Resize(60, 20),
        Step::Wait(5_000),
        Step::Resize(136, 40),
        Step::Hook {
            slot: 3,
            ev: Ev::Question,
        },
        Step::Wait(3_000),
    ];
    assert_eq!(run_case(&steps), None);
}
