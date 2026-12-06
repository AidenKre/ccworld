//! Agreement tests for names and stray files: the labels the oracle expects for each corpus
//! name, numbered clashes, and the ships that stray session files make, held to the real app.

use super::*;
use crate::steps::{Line, Stray};

fn start(slot: u8, name: u8) -> Step {
    Step::Start { slot, name }
}

fn hook(slot: u8, ev: Ev) -> Step {
    Step::Hook { slot, ev }
}

/// Runs `steps`: no rule may break, the oracle keeps its say to the end and the rules judge the
/// ticks.
fn agree(steps: &[Step]) {
    let _ = take_judged();
    assert_eq!(run_case(steps), None, "{steps:?}");
    let judged = take_judged();
    assert!(judged.lost.is_empty(), "{:?} {steps:?}", judged.lost);
    assert!(judged.tally.judged > 30, "{:?}", judged.tally);
}

#[test]
fn every_corpus_name_is_found_under_its_expected_label_on_a_blocked_ship() {
    for name in 0..u8::try_from(NAMES.len()).unwrap() {
        agree(&[
            start(0, name),
            Step::Wait(6_000),
            hook(0, Ev::Prompt),
            hook(0, Ev::Permission),
            Step::Wait(4_000),
            hook(0, Ev::Resolve),
            hook(0, Ev::Stop),
            Step::Wait(4_000),
        ]);
    }
}

#[test]
fn sessions_with_one_name_are_numbered_in_start_order() {
    agree(&[
        start(0, 0),
        start(1, 0),
        start(2, 0),
        Step::Wait(6_000),
        hook(2, Ev::Prompt),
        hook(2, Ev::Permission),
        hook(1, Ev::Prompt),
        hook(1, Ev::Permission),
        Step::Wait(4_000),
        Step::Gone {
            slot: 0,
            crash: false,
        },
        Step::Wait(70_000),
    ]);
}

#[test]
fn names_that_clean_to_the_same_label_are_numbered() {
    agree(&[
        start(0, 3),
        start(1, 19),
        start(2, 4),
        Step::Wait(6_000),
        hook(1, Ev::Prompt),
        hook(1, Ev::Stop),
        Step::Wait(4_000),
    ]);
}

#[test]
fn whole_stray_files_make_ships_and_the_others_do_not() {
    for shape in [Stray::Exact, Stray::Link, Stray::Early10, Stray::Early11] {
        let mut steps = vec![start(0, 0), Step::Wait(6_000)];
        steps.extend([Step::Stray { n: 1, shape }, Step::Wait(8_000)]);
        steps.extend([hook(0, Ev::Prompt), Step::Wait(3_000)]);
        agree(&steps);
    }
}

#[test]
fn a_stray_ship_goes_when_its_file_is_replaced_by_one_the_app_skips() {
    agree(&[
        start(0, 0),
        Step::Stray {
            n: 2,
            shape: Stray::Exact,
        },
        Step::Wait(8_000),
        Step::Stray {
            n: 2,
            shape: Stray::Oversize,
        },
        Step::Wait(20_000),
        Step::Transcript {
            slot: 0,
            line: Line::User,
        },
        Step::Wait(3_000),
    ]);
}
