//! Tests of runs where the oracle cannot see plainly what the app does: a session just started
//! changing state, a transcript that cannot be written.

use super::*;
use crate::steps::{Fault, Line};

/// Hunt seed 852569: a session still sailing in errs, is blocked and is limited, and with the
/// clock set back past the app's start no notice marks those as events.
#[test]
fn changes_of_a_session_still_sailing_in_are_one_shot_events() {
    let steps = [
        Step::Fault(Fault::TextScale),
        Step::Wait(36_695),
        Step::Jump(-112),
        Step::Start { slot: 1, name: 1 },
        Step::Transcript {
            slot: 1,
            line: Line::Error,
        },
        Step::Wait(1_250),
        Step::Hook {
            slot: 1,
            ev: Ev::Permission,
        },
        Step::Wait(614),
        Step::Transcript {
            slot: 1,
            line: Line::Limit,
        },
        Step::Wait(2_500),
    ];
    assert_eq!(run_case(&steps), None);
}

/// Hunt seed 841366: the project directory of the long name (10) is longer than a file name
/// may be, so the transcript line is never written.
#[test]
fn a_line_for_a_transcript_that_cannot_be_written_is_not_expected() {
    for line in [Line::Limit, Line::Error] {
        let steps = [
            Step::Start { slot: 0, name: 10 },
            Step::Transcript { slot: 0, line },
            Step::Wait(4_920),
        ];
        assert_eq!(run_case(&steps), None, "{line:?}");
    }
}
