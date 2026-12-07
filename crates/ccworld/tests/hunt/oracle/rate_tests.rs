//! Tests of what the oracle says about a rate limit and its silent minute (R12, R14).

use super::tests::{play, start};
use super::tests_machine::{ev, state};
use super::*;

#[test]
fn a_rate_limit_is_an_error_only_after_a_silent_minute() {
    let mut o = Oracle::new((136, 40));
    let steps = [
        start(0),
        ev(Ev::Prompt),
        ev(Ev::FailRate),
        Step::Wait(59_000),
    ];
    play(&mut o, &steps);
    assert_eq!(o.known().unwrap()[0].state, State::Working);
    play(&mut o, &[Step::Wait(1_000)]);
    let k = o.known().unwrap();
    assert_eq!(
        (k[0].state, k[0].also.clone()),
        (State::Error, vec![State::Working])
    );
    // A prompt or a reply after the error began ends the wait.
    let tool = Step::Transcript {
        slot: 0,
        line: Line::Tool,
    };
    for ends in [ev(Ev::Prompt), tool] {
        let steps = [ev(Ev::Prompt), ev(Ev::FailRate), ends, Step::Wait(70_000)];
        assert_eq!(state(&steps), Some(State::Working));
    }
    let steps = [
        ev(Ev::Prompt),
        ev(Ev::FailRate),
        ev(Ev::IdleNote),
        Step::Wait(70_000),
    ];
    assert_eq!(state(&steps), Some(State::Error));
    let steps = [ev(Ev::Prompt), ev(Ev::FailRate), ev(Ev::IdleNote)];
    assert_eq!(state(&steps), Some(State::Working));
}

#[test]
fn a_session_that_moves_on_after_a_rate_limit_is_not_an_error() {
    // R14: the minute is for a session that stays silent; a turn's end or a new session is not.
    for (ends, then) in [
        (ev(Ev::Stop), State::Done),
        (ev(Ev::Clear), State::Idle),
        (ev(Ev::Fail), State::Error),
    ] {
        let steps = [ev(Ev::Prompt), ev(Ev::FailRate), ends, Step::Wait(70_000)];
        assert_eq!(state(&steps), Some(then));
    }
    let steps = [
        ev(Ev::Prompt),
        ev(Ev::FailRate),
        start(0),
        Step::Wait(70_000),
    ];
    assert_eq!(state(&steps), Some(State::Idle));
}

#[test]
fn a_prompt_opened_after_a_rate_limit_stands_after_its_minute() {
    let steps = [
        ev(Ev::Prompt),
        ev(Ev::FailRate),
        ev(Ev::Permission),
        Step::Wait(70_000),
    ];
    assert_eq!(state(&steps), Some(State::Blocked));
    let steps = [
        ev(Ev::Prompt),
        ev(Ev::FailRate),
        ev(Ev::Permission),
        ev(Ev::Resolve),
        Step::Wait(70_000),
    ];
    assert_eq!(state(&steps), Some(State::Working));
}

#[test]
fn a_rate_limit_clears_the_prompt_older_than_it_after_its_minute() {
    // R12 (`StopFailure` clears a prompt) with R14 (a rate limit is an error after a minute).
    for waits in [ev(Ev::Question), ev(Ev::Permission)] {
        let steps = [
            ev(Ev::Prompt),
            waits.clone(),
            ev(Ev::FailRate),
            Step::Wait(30_000),
        ];
        assert_eq!(state(&steps), Some(State::Blocked));
        let steps = [ev(Ev::Prompt), waits, ev(Ev::FailRate), Step::Wait(70_000)];
        assert_eq!(state(&steps), Some(State::Error));
    }
}

#[test]
fn a_rate_limit_for_no_session_is_not_said_plainly() {
    let mut o = Oracle::new((136, 40));
    o.step(&ev(Ev::FailRate));
    assert!(o.lost_because().is_some_and(|w| w.contains("rate limit")));
}

#[test]
fn an_idle_note_racing_a_reply_that_ends_a_rate_limit_wait_is_not_said_plainly() {
    let tool = Step::Transcript {
        slot: 0,
        line: Line::Tool,
    };
    let mut o = Oracle::new((136, 40));
    let steps = [start(0), ev(Ev::Prompt), ev(Ev::FailRate), tool.clone()];
    play(&mut o, &steps);
    assert_eq!(o.lost_because(), None);
    play(&mut o, &[ev(Ev::IdleNote)]);
    assert!(o.lost_because().is_some_and(|w| w.contains("raced")));
    // After the lag the wait is over and the note ends the turn.
    let steps = [
        ev(Ev::Prompt),
        ev(Ev::FailRate),
        tool,
        Step::Wait(2_000),
        ev(Ev::IdleNote),
    ];
    assert_eq!(state(&steps), Some(State::Done));
}

#[test]
fn a_prompt_or_reply_line_as_a_rate_limit_minute_ends_is_not_said_plainly() {
    // R14, hunt seed 831145: the app may read the line before or after the error fires, so the
    // last 2 s of the minute are not said, for a prompt as for a reply.
    for line in [Line::User, Line::Tool] {
        let step = Step::Transcript { slot: 0, line };
        for (wait, lost) in [
            (30_000, false),
            (56_000, false),
            (58_000, true),
            (59_500, true),
        ] {
            let mut o = Oracle::new((136, 40));
            let steps = [start(0), ev(Ev::Prompt), ev(Ev::FailRate), Step::Wait(wait)];
            play(&mut o, &steps);
            play(&mut o, std::slice::from_ref(&step));
            assert_eq!(o.lost_because().is_some(), lost, "{line:?} after {wait} ms");
        }
    }
}

#[test]
fn a_subagents_prompt_during_a_rate_limit_minute_is_not_said_plainly() {
    // R14 names a newer line in the main transcript; a subagent's prompt writes none there.
    let mut o = Oracle::new((136, 40));
    let steps = [start(0), ev(Ev::Prompt), ev(Ev::FailRate)];
    play(&mut o, &steps);
    assert_eq!(o.lost_because(), None);
    play(&mut o, &[ev(Ev::PermissionSub)]);
    assert!(o.lost_because().is_some_and(|w| w.contains("subagent")));
    // With no minute pending the same prompt is followed, and the minute still ends in an error
    // when the main agent's own prompt is the only one open.
    let mut o = Oracle::new((136, 40));
    play(&mut o, &[start(0), ev(Ev::Prompt), ev(Ev::PermissionSub)]);
    assert_eq!(o.lost_because(), None);
    let steps = [ev(Ev::Prompt), ev(Ev::FailRate), ev(Ev::Permission)];
    assert_eq!(
        state(&[steps.as_slice(), &[Step::Wait(70_000)]].concat()),
        Some(State::Blocked)
    );
}
