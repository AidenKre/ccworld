//! Tests of runs that once broke a rule because the oracle, not the app, was wrong: a rate
//! limit that a session moves on from, one on a prompt, a start lost to a torn line, and a
//! subagent's result just after an error line.

use super::*;
use crate::steps::Line;

#[test]
fn a_session_that_moves_on_after_a_rate_limit_keeps_every_rule() {
    // hunt seeds 811557, 810211 and 820867: the app takes a turn's end or a new session as the
    // end of the rate limit's minute, and so does the oracle.
    for ends in [
        Step::Hook {
            slot: 0,
            ev: Ev::Stop,
        },
        Step::Hook {
            slot: 0,
            ev: Ev::Clear,
        },
        Step::Start { slot: 0, name: 0 },
    ] {
        let steps = [
            Step::Start { slot: 0, name: 0 },
            Step::Hook {
                slot: 0,
                ev: Ev::FailRate,
            },
            ends,
            // Jumps most of the minute, so that only its edge is ticked through.
            Step::Jump(50),
            Step::Wait(15_000),
        ];
        assert_eq!(run_case(&steps), None);
    }
}

#[test]
fn a_rate_limit_on_a_prompt_ends_in_an_error_after_its_minute() {
    // hunt seeds 813412 and 821045.
    for ev in [Ev::Question, Ev::Permission] {
        let steps = [
            Step::Start { slot: 0, name: 0 },
            Step::Hook { slot: 0, ev },
            Step::Hook {
                slot: 0,
                ev: Ev::FailRate,
            },
            Step::Jump(50),
            Step::Wait(15_000),
        ];
        assert_eq!(run_case(&steps), None);
    }
}

#[test]
fn a_start_lost_to_a_torn_line_keeps_every_rule() {
    // hunt seed 821143: the question stands because the start that would close it was torn.
    let steps = [
        Step::Hook {
            slot: 0,
            ev: Ev::Question,
        },
        Step::Tear { slot: 0 },
        Step::Start { slot: 0, name: 0 },
        Step::Wait(501),
    ];
    assert_eq!(run_case(&steps), None);
}

#[test]
fn a_subagent_result_just_after_an_error_line_keeps_every_rule() {
    // hunt seed 8237419067478: read with the line, the subagent's own result leaves the error
    // (R16); the oracle cannot tell whether the app read the line first.
    let steps = [
        Step::Start { slot: 0, name: 0 },
        Step::Transcript {
            slot: 0,
            line: Line::Error,
        },
        Step::Hook {
            slot: 0,
            ev: Ev::ResolveSub,
        },
        Step::Wait(6_103),
    ];
    assert_eq!(run_case(&steps), None);
}
