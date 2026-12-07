//! Tests of the oracle's state machine and its clock: the spec's R12 to R15 line by line.

use super::machine::{Call, Tool};
use super::tests::{after, hook, play, start, tick};
use super::*;

#[test]
fn a_junk_payload_leaves_a_torn_line_for_the_next_real_event() {
    let mut o = Oracle::new((136, 40));
    let steps = [
        start(0),
        Step::Tear { slot: 0 },
        hook(0, Ev::Junk(1)),
        hook(0, Ev::Permission),
    ];
    assert_eq!(after(&mut o, &steps).unwrap()[0].1, State::Idle);
}

#[test]
fn a_restart_of_a_limited_session_leaves_it_limited() {
    let limit = || Step::Transcript {
        slot: 0,
        line: Line::Limit,
    };
    let mut o = Oracle::new((136, 40));
    assert!(after(&mut o, &[start(0), limit()]).is_some());
    o.step(&start(0));
    assert_eq!(o.state_of(0), Some(State::Limit));
    let mut o = Oracle::new((136, 40));
    assert!(after(&mut o, &[start(0), limit()]).is_some());
    o.step(&hook(0, Ev::Start));
    assert_eq!(o.state_of(0), Some(State::Limit));
}

/// The state of session 0 after it has started and `steps` were played and the screen had a
/// moment to follow, if the oracle says.
fn state(steps: &[Step]) -> Option<State> {
    let mut o = Oracle::new((136, 40));
    let mut all = vec![start(0)];
    all.extend_from_slice(steps);
    play(&mut o, &all);
    o.known().map(|k| k[0].state)
}

fn ev(ev: Ev) -> Step {
    hook(0, ev)
}

#[test]
fn a_prompt_closes_only_for_its_own_call_and_agent() {
    // R12: another call of the same tool, or a subagent's result, never clears a prompt.
    let two = [ev(Ev::Prompt), ev(Ev::Permission), ev(Ev::PermissionB)];
    assert_eq!(state(&two), Some(State::Blocked));
    let mut one = two.to_vec();
    one.push(ev(Ev::ResolveB));
    assert_eq!(state(&one), Some(State::Blocked));
    one.push(ev(Ev::Resolve));
    assert_eq!(state(&one), Some(State::Working));
    let sub = [
        ev(Ev::Permission),
        ev(Ev::PermissionSub),
        ev(Ev::ResolveSub),
    ];
    assert_eq!(state(&sub), Some(State::Blocked));
    let both = [ev(Ev::Permission), ev(Ev::PermissionSub), ev(Ev::Resolve)];
    assert_eq!(state(&both), Some(State::Blocked));
    let all = [ev(Ev::PermissionSub), ev(Ev::Resolve)];
    assert_eq!(state(&all), Some(State::Blocked));
    let stopped = [ev(Ev::PermissionSub), ev(Ev::SubStop)];
    assert_eq!(state(&stopped), Some(State::Working));
}

#[test]
fn a_result_of_the_failed_call_clears_it_like_any_result() {
    let steps = [ev(Ev::Prompt), ev(Ev::Permission), ev(Ev::ResolveFail)];
    assert_eq!(state(&steps), Some(State::Working));
}

#[test]
fn a_question_is_answered_by_its_own_id_and_a_later_one_stays_open() {
    let steps = [ev(Ev::Question), ev(Ev::Question), ev(Ev::Resolve)];
    assert_eq!(state(&steps), Some(State::Blocked));
    let again = [ev(Ev::Question), ev(Ev::Resolve), ev(Ev::Question)];
    assert_eq!(state(&again), Some(State::Blocked));
}

#[test]
fn a_notice_blocks_only_a_session_with_no_prompt_and_any_result_ends_it() {
    assert_eq!(
        state(&[ev(Ev::Prompt), ev(Ev::PermNote)]),
        Some(State::Blocked)
    );
    let steps = [ev(Ev::PermNote), ev(Ev::Resolve)];
    assert_eq!(state(&steps), Some(State::Working));
    let steps = [ev(Ev::Plan), ev(Ev::PermNote), ev(Ev::Resolve)];
    assert_eq!(state(&steps), Some(State::Working));
    assert_eq!(
        state(&[ev(Ev::Stop), ev(Ev::PermNote)]),
        Some(State::Blocked)
    );
}

#[test]
fn a_stop_with_background_tasks_keeps_the_session_working() {
    assert_eq!(
        state(&[ev(Ev::Prompt), ev(Ev::StopBg)]),
        Some(State::Working)
    );
    let steps = [ev(Ev::Prompt), ev(Ev::StopBg), ev(Ev::Stop)];
    assert_eq!(state(&steps), Some(State::Done));
    let steps = [ev(Ev::Permission), ev(Ev::StopBg)];
    assert_eq!(state(&steps), Some(State::Working));
    let steps = [ev(Ev::PermissionSub), ev(Ev::StopBg)];
    assert_eq!(state(&steps), Some(State::Blocked));
}

#[test]
fn session_starts_by_source() {
    for source in [Ev::Resume, Ev::Clear, Ev::Start] {
        let steps = [ev(Ev::Prompt), ev(Ev::Permission), ev(source)];
        assert_eq!(state(&steps), Some(State::Idle), "{source:?}");
    }
    let steps = [ev(Ev::Stop), ev(Ev::CompactStart)];
    assert_eq!(state(&steps), Some(State::Working));
}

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
fn a_start_lost_to_a_torn_line_leaves_the_events_queued_before_it_unsaid() {
    let mut o = Oracle::new((136, 40));
    o.step(&hook(0, Ev::Question));
    o.step(&Step::Tear { slot: 0 });
    o.step(&start(0));
    assert!(
        o.lost_because()
            .is_some_and(|w| w.contains("queued before the start"))
    );
}

#[test]
fn a_rate_limit_for_no_session_is_not_said_plainly() {
    let mut o = Oracle::new((136, 40));
    o.step(&ev(Ev::FailRate));
    assert!(o.lost_because().is_some_and(|w| w.contains("rate limit")));
}

#[test]
fn a_working_session_whose_file_says_idle_is_anchored_after_five_seconds() {
    let idle = Step::File {
        slot: 0,
        kind: FileKind::Idle,
    };
    let busy = Step::File {
        slot: 0,
        kind: FileKind::Busy,
    };
    let run = |steps: &[Step]| state(&[&[ev(Ev::Prompt), idle.clone()][..], steps].concat());
    assert_eq!(run(&[Step::Wait(4_600)]), Some(State::Working));
    assert_eq!(run(&[Step::Wait(5_200)]), Some(State::Idle));
    // Any event since, a busy file or a pending rate limit keeps it working.
    let later = [ev(Ev::Resolve), Step::Wait(9_000)];
    assert_eq!(run(&later), Some(State::Working));
    assert_eq!(run(&[busy, Step::Wait(9_000)]), Some(State::Working));
    let rate = [ev(Ev::FailRate), Step::Wait(9_000)];
    assert_eq!(run(&rate), Some(State::Working));
    assert_eq!(state(&[idle.clone(), Step::Wait(9_000)]), Some(State::Idle));
    // A session that is not working is left alone.
    let blocked = [ev(Ev::Prompt), ev(Ev::Plan), idle, Step::Wait(9_000)];
    assert_eq!(state(&blocked), Some(State::Blocked));
}

#[test]
fn a_forward_jump_lets_the_clocks_run_out_and_a_backward_one_changes_no_state() {
    let steps = [ev(Ev::Prompt), ev(Ev::FailRate), Step::Jump(61)];
    assert_eq!(state(&steps), Some(State::Error));
    assert_eq!(
        state(&[ev(Ev::Prompt), Step::Jump(-30)]),
        Some(State::Working)
    );
    // An event stamped before a prompt never clears it (R12).
    let steps = [
        ev(Ev::Prompt),
        ev(Ev::Permission),
        Step::Jump(-30),
        ev(Ev::Resolve),
    ];
    assert_eq!(state(&steps), Some(State::Blocked));
    let steps = [ev(Ev::Permission), Step::Jump(-30), ev(Ev::Stop)];
    assert_eq!(state(&steps), Some(State::Blocked));
    let steps = [ev(Ev::Permission), Step::Jump(30), ev(Ev::Resolve)];
    assert_eq!(state(&steps), Some(State::Working));
}

#[test]
fn a_plan_limit_lifts_at_its_reset_and_holds_again_if_the_clock_goes_back() {
    let limit = Step::Transcript {
        slot: 0,
        line: Line::Limit,
    };
    let hour = i32::try_from(LIMIT_LASTS_MS / 1_000).unwrap();
    let half = [limit.clone(), Step::Jump(hour / 2)];
    assert_eq!(state(&half), Some(State::Limit));
    assert_eq!(state(&[limit.clone(), Step::Jump(hour)]), Some(State::Idle));
    let mut o = Oracle::new((136, 40));
    let steps = [start(0), limit.clone(), Step::Jump(hour)];
    assert_eq!(after(&mut o, &steps).unwrap()[0].1, State::Idle);
    assert_eq!(o.lost_because(), None);
    assert_eq!(after(&mut o, &[Step::Jump(-60)]), None);
    assert!(o.lost_because().is_some_and(|w| w.contains("went back")));
    // A limit written as the reset nears may be read after it.
    let mut late = Oracle::new((136, 40));
    let steps = [start(0), Step::Jump(hour - 1), limit];
    assert_eq!(after(&mut late, &steps), None);
    assert!(late.lost_because().is_some_and(|w| w.contains("lifted")));
}

#[test]
fn events_for_a_session_that_is_not_there_wait_and_a_start_resets_the_session() {
    let mut o = Oracle::new((136, 40));
    let steps = [hook(1, Ev::Permission), hook(1, Ev::Stop), start(1)];
    let got = after(&mut o, &steps).unwrap();
    assert_eq!(got, [("dockside".into(), State::Idle, true)]);
    assert_eq!(o.lost_because(), None);
    // After the session left, its events wait as well.
    let gone = Step::Gone {
        slot: 1,
        crash: true,
    };
    let steps = [gone, hook(1, Ev::Permission), start(1)];
    assert_eq!(after(&mut o, &steps).unwrap()[0].1, State::Idle);
    assert_eq!(o.lost_because(), None);
}

#[test]
fn a_session_that_comes_back_without_a_start_is_not_said_plainly() {
    let torn = Step::File {
        slot: 0,
        kind: FileKind::Torn(2),
    };
    let busy = Step::File {
        slot: 0,
        kind: FileKind::Busy,
    };
    for back in [busy, ev(Ev::Prompt)] {
        let mut o = Oracle::new((136, 40));
        play(&mut o, &[start(0), torn.clone(), back.clone()]);
        let said = o.lost_because().unwrap_or_default();
        assert!(said.contains("came back"), "{back:?}: {said}");
    }
    // A crashed session stays dead whatever is written.
    let mut o = Oracle::new((136, 40));
    let crash = Step::Gone {
        slot: 0,
        crash: true,
    };
    play(&mut o, &[start(0), crash, ev(Ev::Prompt)]);
    assert_eq!(o.lost_because(), None);
}

#[test]
fn a_damaged_session_file_takes_the_session_out_of_the_next_scan() {
    let mut o = Oracle::new((136, 40));
    play(&mut o, &[start(0), start(1), Step::Wait(START_TICKS * 200)]);
    o.step(&Step::File {
        slot: 1,
        kind: FileKind::Garbage(3),
    });
    let known = o.known().unwrap();
    assert!(known[1].maybe && !known[1].settled);
    for _ in 0..VANISH_TICKS {
        tick(&mut o);
    }
    assert_eq!(o.known().unwrap().len(), 1);
    assert_eq!(o.lost_because(), None);
}

#[test]
fn a_session_that_restarts_as_it_leaves_keeps_a_rate_limit_wait() {
    let mut o = Oracle::new((136, 40));
    let gone = Step::Gone {
        slot: 0,
        crash: false,
    };
    let steps = [start(0), ev(Ev::Prompt), ev(Ev::FailRate), gone, start(0)];
    play(&mut o, &steps);
    assert!(o.lost_because().is_some_and(|w| w.contains("rate limit")));
}

#[test]
fn a_torn_transcript_line_loses_the_next_line_that_matters() {
    let torn = Step::Transcript {
        slot: 0,
        line: Line::Torn(4),
    };
    let error = Step::Transcript {
        slot: 0,
        line: Line::Error,
    };
    let mut o = Oracle::new((136, 40));
    play(&mut o, &[start(0), torn.clone(), error.clone()]);
    let said = o.lost_because().unwrap_or_default();
    assert!(said.contains("torn transcript"), "{said}");
    // The loss is one line: a whole line after it is read.
    let mut o = Oracle::new((136, 40));
    let tool = Step::Transcript {
        slot: 0,
        line: Line::Tool,
    };
    play(&mut o, &[start(0), torn, tool, error]);
    assert_eq!(o.lost_because(), None);
}

#[test]
fn a_line_stamped_no_later_than_an_event_is_not_said_plainly() {
    let error = Step::Transcript {
        slot: 0,
        line: Line::Error,
    };
    let mut o = Oracle::new((136, 40));
    play(&mut o, &[start(0), ev(Ev::Prompt), Step::Jump(-30), error]);
    assert!(o.lost_because().is_some_and(|w| w.contains("no later")));
}

#[test]
fn a_timed_change_is_a_window_that_opens_a_little_early() {
    let mut o = Oracle::new((136, 40));
    let steps = [
        start(0),
        ev(Ev::Prompt),
        ev(Ev::FailRate),
        Step::Wait(59_400),
    ];
    play(&mut o, &steps);
    let k = o.known().unwrap();
    assert_eq!(k[0].state, State::Working);
    assert_eq!(k[0].also, [State::Error]);
    assert!(!k[0].firm());
    // A change by the clock enters an attention state the watch is told of.
    let mut entered = false;
    for _ in 0..40 {
        entered |= tick(&mut o);
    }
    assert!(entered);
}

#[test]
fn a_burst_that_may_hide_an_unread_line_is_not_said_plainly() {
    let limit = Step::Transcript {
        slot: 0,
        line: Line::Limit,
    };
    let burst = |kb| Step::Transcript {
        slot: 0,
        line: Line::Huge(kb),
    };
    let mut o = Oracle::new((136, 40));
    play(&mut o, &[start(0), limit.clone(), burst(900)]);
    assert_eq!(o.lost_because(), None);
    play(&mut o, &[burst(2_000)]);
    assert!(o.lost_because().is_some_and(|w| w.contains("burst")));
    // Once the line has been read, a burst hides nothing.
    let mut o = Oracle::new((136, 40));
    play(&mut o, &[start(0), limit, Step::Wait(2_000), burst(2_000)]);
    assert_eq!(o.lost_because(), None);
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
        for (wait, lost) in [(30_000, false), (57_900, false), (58_000, true), (59_500, true)] {
            let mut o = Oracle::new((136, 40));
            let steps = [start(0), ev(Ev::Prompt), ev(Ev::FailRate), Step::Wait(wait)];
            play(&mut o, &steps);
            play(&mut o, &[step.clone()]);
            assert_eq!(o.lost_because().is_some(), lost, "{line:?} after {wait} ms");
        }
    }
}

#[test]
fn a_result_older_than_the_turns_end_leaves_done_and_error_alone() {
    let post = |ts, agent| Event {
        ts,
        agent,
        kind: Kind::Post(Call {
            tool: Some(Tool::Bash),
            detail: 0,
            id: None,
        }),
    };
    let stop = |kind| Event {
        ts: 300,
        agent: Agent::Main,
        kind,
    };
    for (end, state) in [(Kind::Stop(false), State::Done), (Kind::Fail, State::Error)] {
        for agent in [Agent::Main, Agent::Sub] {
            let mut m = Machine::fresh();
            m.apply(stop(end));
            m.apply(post(250, agent));
            assert_eq!(m.state, state, "{end:?} {agent:?}");
        }
        let mut m = Machine::fresh();
        m.apply(stop(end));
        m.apply(post(300, Agent::Main));
        assert_eq!(m.state, State::Working, "{end:?} at the same time");
    }
}

#[test]
fn a_late_answer_after_a_stop_with_background_tasks_still_clears_a_subagents_prompt() {
    let call = Call {
        tool: Some(Tool::Bash),
        detail: 0,
        id: None,
    };
    let ev = |ts, agent, kind| Event { ts, agent, kind };
    let mut m = Machine::fresh();
    m.apply(ev(200, Agent::Sub, Kind::Block(call)));
    m.apply(ev(300, Agent::Main, Kind::Stop(true)));
    assert_eq!(m.state, State::Blocked);
    m.apply(ev(250, Agent::Sub, Kind::Post(call)));
    assert_eq!(m.state, State::Working);
}

#[test]
fn a_result_older_than_an_idle_note_leaves_done_alone() {
    let call = Call {
        tool: Some(Tool::Bash),
        detail: 0,
        id: None,
    };
    let mut m = Machine::fresh();
    m.apply(Event {
        ts: 100,
        agent: Agent::Main,
        kind: Kind::Prompt,
    });
    m.apply(Event {
        ts: 300,
        agent: Agent::Main,
        kind: Kind::Idle,
    });
    assert_eq!(m.state, State::Done);
    m.apply(Event {
        ts: 250,
        agent: Agent::Main,
        kind: Kind::Post(call),
    });
    assert_eq!(m.state, State::Done);
}
