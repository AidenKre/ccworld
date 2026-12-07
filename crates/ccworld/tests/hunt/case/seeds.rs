//! Runs of the real app that hunt seeds broke, shrunk, each held to every rule: the oracle gaps
//! they showed are closed.

use super::*;
use crate::steps::{EvShape, Fault, Line, Stray};

/// Hunt seed 1038, shrunk: two sessions with one name, one of which changes state while the
/// other's label is up; the screen may show either state under the shared label.
#[test]
fn a_shared_name_may_show_the_state_a_mate_is_leaving() {
    let steps = [
        Step::Start { slot: 1, name: 2 },
        Step::Events {
            slot: 0,
            shape: EvShape::Bytes(vec![]),
        },
        Step::Start { slot: 0, name: 2 },
        Step::Wait(200),
        Step::Hook {
            slot: 0,
            ev: Ev::Stop,
        },
        Step::Wait(465),
        Step::Transcript {
            slot: 0,
            line: Line::Error,
        },
    ];
    assert_eq!(run_case(&steps), None);
}

/// Hunt seed 393, shrunk: a session that ended on an error and starts again before the app has
/// looked at the files is still on the screen as it was.
#[test]
fn a_session_that_comes_back_at_once_may_still_show_what_it_was() {
    use Line;
    let steps = [
        Step::Start { slot: 1, name: 1 },
        Step::Wait(4_852),
        Step::Transcript {
            slot: 1,
            line: Line::Error,
        },
        Step::File {
            slot: 1,
            kind: FileKind::Torn(0),
        },
        Step::Start { slot: 2, name: 0 },
        Step::Jump(-3),
        Step::Events {
            slot: 0,
            shape: EvShape::Line(0),
        },
        Step::File {
            slot: 2,
            kind: FileKind::Torn(0),
        },
        Step::Wait(212),
        Step::Start { slot: 1, name: 1 },
        Step::Transcript {
            slot: 0,
            line: Line::Model(0),
        },
    ];
    assert_eq!(run_case(&steps), None);
}

/// Hunt seed 863, shrunk by hand: after the oracle gives up, a ship changing zone five times in
/// seven seconds is still motion the budget does not hold.
#[test]
fn a_lost_oracle_still_takes_a_hook_for_a_ship_that_may_sail() {
    let hook = |slot, ev| Step::Hook { slot, ev };
    let steps = [
        Step::Start { slot: 1, name: 0 },
        Step::Start { slot: 1, name: 0 },
        Step::Wait(38_828),
        hook(0, Ev::Plan),
        Step::Wait(26_515),
        Step::Jump(-18_900),
        Step::Tear { slot: 0 },
        Step::Bytes {
            bytes: vec![],
            cut: 0,
        },
        Step::Start { slot: 0, name: 0 },
        Step::Events {
            slot: 0,
            shape: EvShape::Bytes(vec![]),
        },
        Step::Wait(5_001),
        Step::File {
            slot: 2,
            kind: FileKind::Torn(0),
        },
        Step::Bytes {
            bytes: vec![],
            cut: 0,
        },
        hook(0, Ev::Junk(0)),
        hook(0, Ev::Start),
        Step::Start { slot: 16, name: 13 },
        Step::Start { slot: 0, name: 1 },
        hook(0, Ev::Stop),
        Step::Wait(1_092),
        hook(0, Ev::Fail),
        Step::Wait(296),
        hook(1, Ev::Prompt),
        Step::Wait(283),
        hook(1, Ev::Stop),
        Step::Wait(1_329),
        hook(1, Ev::Permission),
        Step::Wait(276),
        Step::Transcript {
            slot: 1,
            line: Line::Limit,
        },
        Step::Wait(2_500),
        hook(1, Ev::Prompt),
        Step::Wait(557),
        Step::Wait(352),
    ];
    assert_eq!(run_case(&steps), None);
}

/// Hunt seed 882226, shrunk: a stray session file the app has read turns unreadable; the last
/// good read stands in for it, so its ship stays and the top bar still counts it.
#[test]
fn a_stray_file_turned_unreadable_still_counts_as_a_session() {
    let stray = |shape| Step::Stray { n: 3, shape };
    let steps = [
        Step::Start { slot: 0, name: 0 },
        stray(Stray::Exact),
        Step::Wait(2_000),
        stray(Stray::Locked),
        Step::Wait(8_362),
    ];
    assert_eq!(run_case(&steps), None);
}

/// Hunt seed 880182: a session that finished crashes and starts again under another name before
/// the app's liveness probe saw it go, and a torn event line swallows the start: to the app it is
/// still the finished session.
#[test]
fn a_restart_lost_to_a_torn_line_right_after_a_crash_may_show_the_old_state() {
    let steps = [
        Step::Start { slot: 0, name: 0 },
        Step::Hook {
            slot: 0,
            ev: Ev::Prompt,
        },
        Step::Wait(5_092),
        Step::Hook {
            slot: 0,
            ev: Ev::IdleNote,
        },
        Step::Jump(1),
        Step::Gone {
            slot: 0,
            crash: true,
        },
        Step::Tear { slot: 0 },
        Step::Start { slot: 0, name: 2 },
        Step::Wait(6_000),
    ];
    assert_eq!(run_case(&steps), None);
}

/// Hunt seed 890219: the clock steps back between a prompt and a restart of the session, then
/// ccworld restarts and replays the two events in stamp order.
#[test]
fn a_restart_after_events_stamped_out_of_order_breaks_no_rule() {
    let steps = [
        Step::Start { slot: 0, name: 0 },
        Step::Hook {
            slot: 0,
            ev: Ev::Prompt,
        },
        Step::Jump(-1),
        Step::Start { slot: 0, name: 0 },
        Step::Restart,
        Step::Wait(10_001),
    ];
    assert_eq!(run_case(&steps), None);
}

/// Hunt seed 892092: a prompt line written before the session starts, then the clock steps
/// back and the plan limit line comes, stamped before the prompt line.
#[test]
fn a_limit_line_stamped_before_an_earlier_prompt_line_breaks_no_rule() {
    let steps = [
        Step::Transcript {
            slot: 0,
            line: Line::User,
        },
        Step::Jump(-1),
        Step::Start { slot: 0, name: 0 },
        Step::Transcript {
            slot: 0,
            line: Line::Limit,
        },
        Step::Wait(5_621),
    ];
    assert_eq!(run_case(&steps), None);
}

/// Hunt seed 890439: the session finishes its turn right after the plan limit line is written,
/// before the app has read it: the screen shows the turn done for a moment, then the limit.
#[test]
fn a_turn_ending_before_its_limit_line_is_read_breaks_no_rule() {
    let steps = [
        Step::Start { slot: 0, name: 0 },
        Step::Wait(200),
        Step::Hook {
            slot: 0,
            ev: Ev::Prompt,
        },
        Step::Wait(6_425),
        Step::Transcript {
            slot: 0,
            line: Line::Limit,
        },
        Step::Hook {
            slot: 0,
            ev: Ev::IdleNote,
        },
        Step::Wait(3_000),
    ];
    assert_eq!(run_case(&steps), None);
}

/// Hunt seed 821412: two forward clock steps of 5 s in a row, each followed at once by the
/// animation (ADR 0014), put two catch-up frames in one window of rule 6. Owner decision
/// 2026-12-07: such a frame is measured, not held to the budget.
#[test]
fn two_forward_clock_steps_in_a_row_break_no_rule() {
    let steps = [
        Step::Fault(Fault::TextScale),
        Step::Start { slot: 1, name: 0 },
        Step::Wait(24_276),
        Step::Bytes {
            bytes: vec![],
            cut: 0,
        },
        Step::Jump(5),
        Step::Jump(5),
        Step::Wait(1_135),
    ];
    assert_eq!(run_case(&steps), None);
}

/// Hunt seed 8237419066835, shrunk: the wall clock steps back 45 minutes, then a session starts
/// and its turn ends. The end is live, not replayed at the start (R17), so it needs the person.
#[test]
fn a_turn_that_ends_after_the_clock_stepped_back_needs_the_person() {
    let steps = [
        Step::Jump(-2_700),
        Step::Start { slot: 0, name: 0 },
        Step::Wait(2_500),
        Step::Hook {
            slot: 0,
            ev: Ev::Stop,
        },
        Step::Wait(2_500),
    ];
    assert_eq!(run_case(&steps), None);
}
