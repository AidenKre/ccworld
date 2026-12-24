//! A turn that ended with background work running (decision 0198).

use super::tests::{blocked, done, file, perm};
use super::{Step, Tracker};
use crate::claude::sessions::{SessionFile, SessionStatus};
use crate::claude::transcript::TranscriptFacts;
use crate::events::EventLine;
use crate::model::types::Activity;

const BUSY: SessionStatus = SessionStatus::Busy;
const IDLE: SessionStatus = SessionStatus::Idle;
const STOP: u64 = 2_000;
const W: Activity = Activity::Working;

/// A turn that ended at `since_ms` with `agents` agents still running.
pub(super) fn agents_out(since_ms: u64, agents: u32) -> Activity {
    Activity::Background {
        since_ms,
        agents,
        tasks: 0,
        seen: false,
    }
}

fn status(status: SessionStatus, updated_ms: u64) -> SessionFile {
    SessionFile {
        status_updated_at_ms: Some(updated_ms),
        ..file(Some(status))
    }
}

fn ev(ts_ms: u64, name: &str) -> EventLine {
    EventLine {
        ts_ms,
        event: name.into(),
        session_id: "s1".to_owned(),
        ..EventLine::default()
    }
}

fn sub(ts_ms: u64, name: &str) -> EventLine {
    EventLine {
        agent_id: Some("a1".to_owned()),
        tool: Some("Bash".to_owned()),
        ..ev(ts_ms, name)
    }
}

fn background(agents: u32, tasks: u32, seen: bool) -> Activity {
    Activity::Background {
        since_ms: STOP,
        agents,
        tasks,
        seen,
    }
}

fn poll(t: &mut Tracker, now_ms: u64, file: &SessionFile, events: &[EventLine]) -> Activity {
    t.step(&Step {
        now_ms,
        file,
        events,
        transcript: None,
    });
    t.activity().clone()
}

/// A turn begun at 1 000 that ended at [`STOP`] with `agents` and `tasks` left running, one
/// agent having said it started when there are any.
fn ended(agents: u32, tasks: u32) -> Tracker {
    let busy = status(BUSY, 1_000);
    let mut t = Tracker::new(&busy, 0);
    let stop = EventLine {
        background_tasks: agents + tasks,
        background_jobs: tasks,
        ..ev(STOP, "Stop")
    };
    let mut events = vec![ev(1_000, "UserPromptSubmit")];
    if agents > 0 {
        events.push(sub(1_500, "SubagentStart"));
    }
    events.push(stop);
    poll(&mut t, STOP, &busy, &events);
    t
}

fn after(agents: u32, tasks: u32, events: &[EventLine]) -> Activity {
    let mut t = ended(agents, tasks);
    poll(&mut t, 3_000, &status(BUSY, 1_000), events)
}

#[test]
fn a_stop_with_work_running_ends_the_turn_and_keeps_what_runs() {
    let t = ended(2, 1);
    assert_eq!(t.activity(), &background(2, 1, false));
    assert_eq!(t.subagents(), 2);
    assert_eq!(t.turn_started_ms(), None);
    // With no agent left, the set of running subagents is over too.
    assert_eq!(ended(0, 1).subagents(), 0);
    assert!(!background(2, 1, false).needs_attention());
    assert!(background(0, 1, false).needs_attention());
    assert!(!background(0, 1, true).needs_attention());
}

#[test]
fn a_running_agents_own_events_leave_the_turn_ended() {
    for name in [
        "PostToolUse",
        "PostToolUseFailure",
        "SubagentStart",
        "SubagentStop",
        "PreCompact",
    ] {
        assert_eq!(
            after(1, 0, &[sub(2_500, name)]),
            background(1, 0, false),
            "{name}"
        );
    }
}

#[test]
fn a_running_agents_prompt_blocks_and_its_answer_returns_to_the_ended_turn() {
    let mut t = ended(1, 0);
    let busy = status(BUSY, 1_000);
    let asks = sub(2_500, "PermissionRequest");
    assert_eq!(
        poll(&mut t, 3_000, &busy, &[asks]),
        blocked(perm("Bash"), 2_500)
    );
    let answered = sub(2_700, "PostToolUse");
    assert_eq!(
        poll(&mut t, 3_000, &busy, &[answered]),
        background(1, 0, false)
    );
}

#[test]
fn the_main_agents_work_ends_the_wait() {
    for name in ["UserPromptSubmit", "PostToolUse", "PreCompact"] {
        assert_eq!(after(1, 1, &[ev(2_500, name)]), W, "{name}");
    }
    let mut limited = ev(2_500, "StopFailure");
    limited.error = Some("rate_limit".to_owned());
    assert_eq!(after(1, 0, &[limited]), W);
    // A line older than the end says nothing about it.
    assert_eq!(
        after(1, 0, &[ev(1_900, "PostToolUse")]),
        background(1, 0, false)
    );
}

#[test]
fn a_second_stop_with_nothing_left_is_done() {
    let idle = status(IDLE, 2_500);
    let mut t = ended(1, 0);
    assert_eq!(
        poll(&mut t, 3_000, &idle, &[ev(2_600, "Stop")]),
        done(2_600)
    );
    assert_eq!(t.subagents(), 0);
}

#[test]
fn a_reply_or_a_later_busy_status_shows_the_session_going_on() {
    let mut t = ended(0, 1);
    assert_eq!(poll(&mut t, 3_000, &status(BUSY, STOP + 1), &[]), W);
    let busy = status(BUSY, 1_000);
    let mut t = ended(1, 0);
    let reply = TranscriptFacts {
        output: vec![(STOP + 1, 5)],
        ..TranscriptFacts::default()
    };
    t.step(&Step {
        now_ms: 3_000,
        file: &busy,
        events: &[],
        transcript: Some(&reply),
    });
    assert_eq!(t.activity(), &W);
}

#[test]
fn agents_that_leave_the_file_idle_for_5_s_are_gone() {
    let idle = status(IDLE, 3_000);
    let mut t = ended(1, 0);
    assert_eq!(poll(&mut t, 7_999, &idle, &[]), background(1, 0, false));
    assert_eq!(poll(&mut t, 8_000, &idle, &[]), done(3_000));
    assert_eq!(t.subagents(), 0);
    let mut t = ended(1, 1);
    assert_eq!(poll(&mut t, 8_000, &idle, &[]), background(0, 1, false));
}

#[test]
fn an_idle_file_says_nothing_about_a_shell_or_about_before_the_end() {
    let mut t = ended(0, 1);
    assert_eq!(
        poll(&mut t, 90_000, &status(IDLE, 3_000), &[]),
        background(0, 1, false)
    );
    let mut t = ended(1, 0);
    assert_eq!(
        poll(&mut t, 90_000, &status(IDLE, STOP), &[]),
        background(1, 0, false)
    );
}

#[test]
fn a_visit_sees_an_ended_turn_only_once_no_agent_runs() {
    let mut t = ended(0, 1);
    t.visit(9_000);
    assert_eq!(t.activity(), &background(0, 1, true));
    // And it stays seen once a side agent's event has passed through.
    let events = [sub(9_500, "SubagentStart")];
    assert_eq!(
        poll(&mut t, 9_600, &status(BUSY, 1_000), &events),
        background(0, 1, true)
    );
    let mut t = ended(1, 1);
    t.visit(9_000);
    assert_eq!(t.activity(), &background(1, 1, false));
}

#[test]
fn an_old_ended_turn_found_at_startup_is_seen() {
    let mut t = ended(0, 1);
    t.settle_replayed(STOP);
    assert_eq!(t.activity(), &background(0, 1, false));
    t.settle_replayed(STOP + 1);
    assert_eq!(t.activity(), &background(0, 1, true));
}
