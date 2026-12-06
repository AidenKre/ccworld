//! Tests of runs against the plan limit's one notice (R50), which the rules hold to a count.

use super::*;
use crate::steps::Line;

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
