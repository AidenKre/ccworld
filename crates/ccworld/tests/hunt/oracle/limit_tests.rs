//! Tests of the plan limit in the oracle (R14): it holds a session until its reset, a prompt
//! begins a turn that ends the hold, and walks of a session reach every move the spec allows.

use std::collections::BTreeSet;

use ccworld::world::rng::Rng;

use super::tests::{after, hook, play, start, tick};
use super::*;
use crate::steps::{MOTIFS, Motif};

fn limit() -> Step {
    Step::Transcript {
        slot: 0,
        line: Line::Limit,
    }
}

/// The state of session 0 after it started, was prompted, hit the plan limit and `steps` ran.
fn limited_then(steps: &[Step]) -> Option<State> {
    let mut o = Oracle::new((136, 40));
    let mut all = vec![start(0), hook(0, Ev::Prompt), limit(), Step::Wait(3_000)];
    all.extend_from_slice(steps);
    after(&mut o, &all)?;
    assert!(o.lost_because().is_none(), "{:?}", o.lost_because());
    o.state_of(0)
}

#[test]
fn a_limit_holds_through_stops_failures_and_restarts() {
    for ev in [Ev::Stop, Ev::Fail, Ev::Resume, Ev::Start, Ev::Compact] {
        let steps = [hook(0, ev), Step::Wait(1_000)];
        assert_eq!(limited_then(&steps), Some(State::Limit), "{ev:?}");
    }
}

#[test]
fn a_prompt_or_a_newer_error_line_ends_the_hold() {
    let prompt = [hook(0, Ev::Prompt), hook(0, Ev::Stop)];
    assert_eq!(limited_then(&prompt), Some(State::Done));
    let error = Step::Transcript {
        slot: 0,
        line: Line::Error,
    };
    assert_eq!(
        limited_then(&[error, Step::Wait(3_000)]),
        Some(State::Error)
    );
}

#[test]
fn a_prompt_open_on_the_person_is_limited_again_when_it_closes() {
    let asked = [hook(0, Ev::Permission)];
    assert_eq!(limited_then(&asked), Some(State::Blocked));
    let answered = [hook(0, Ev::Permission), hook(0, Ev::Resolve)];
    assert_eq!(limited_then(&answered), Some(State::Limit));
    let stopped = [hook(0, Ev::Question), hook(0, Ev::Stop)];
    assert_eq!(limited_then(&stopped), Some(State::Limit));
    let prompted = [hook(0, Ev::Permission), hook(0, Ev::Prompt)];
    assert_eq!(limited_then(&prompted), Some(State::Working));
}

#[test]
fn a_limit_line_waits_behind_a_prompt_and_the_reset_ends_the_hold() {
    let mut o = Oracle::new((136, 40));
    let steps = [
        start(0),
        hook(0, Ev::Permission),
        limit(),
        Step::Wait(3_000),
    ];
    assert_eq!(after(&mut o, &steps).map(|k| k[0].1), Some(State::Blocked));
    play(&mut o, &[hook(0, Ev::Resolve)]);
    assert_eq!(o.state_of(0), Some(State::Limit));
    play(&mut o, &[Step::Jump(3_700)]);
    assert_eq!(o.state_of(0), Some(State::Idle));
    assert_eq!(limited_then(&[Step::Jump(3_700)]), Some(State::Idle));
}

#[test]
fn a_rate_limit_for_a_limited_session_is_not_said() {
    let mut o = Oracle::new((136, 40));
    let steps = [start(0), hook(0, Ev::Prompt), limit(), Step::Wait(3_000)];
    play(&mut o, &steps);
    o.step(&hook(0, Ev::FailRate));
    assert!(o.lost_because().is_some_and(|w| w.contains("rate limit")));
}

/// The walk motif.
fn walk() -> Motif {
    *MOTIFS.iter().find(|m| format!("{m:?}") == "Walk").unwrap()
}

#[test]
fn walks_follow_the_oracle_and_reach_each_move_the_spec_allows() {
    let mut moves = BTreeSet::new();
    for seed in 0..300 {
        let steps = walk().expand(&mut Rng::new(seed));
        let Some(&Step::Start { slot, .. }) = steps.first() else {
            panic!("a walk starts a session");
        };
        let mut o = Oracle::new((136, 40));
        for step in &steps {
            let before = o.state_of(slot);
            play(&mut o, std::slice::from_ref(step));
            if let (Some(from), Some(to)) = (before, o.state_of(slot)) {
                moves.insert(format!("{from:?}>{to:?}"));
            }
        }
        assert!(
            o.lost_because().is_none(),
            "seed {seed}: {:?}",
            o.lost_because()
        );
    }
    let wanted = [
        "Idle>Limit",
        "Working>Limit",
        "Done>Limit",
        "Error>Limit",
        "Blocked>Limit",
        "Limit>Working",
        "Limit>Idle",
        "Limit>Blocked",
        "Limit>Error",
        "Done>Blocked",
        "Done>Error",
        "Error>Blocked",
        "Error>Done",
        "Blocked>Error",
    ];
    for m in wanted {
        assert!(moves.contains(m), "{m} was never walked: {moves:?}");
    }
    // The limit holds through a stop, so a limited session is never finished.
    assert!(!moves.contains("Limit>Done"), "{moves:?}");
}

/// Hunt seed 892092: a line written before the session started is stamped after the limit line
/// because the clock stepped back, so to the app it is the newer line.
#[test]
fn a_limit_line_stamped_before_an_earlier_line_ends_the_oracle() {
    let user = Step::Transcript {
        slot: 0,
        line: Line::User,
    };
    let mut o = Oracle::new((136, 40));
    play(&mut o, &[user.clone(), Step::Jump(-1), start(0), limit()]);
    assert!(o.lost_because().is_some_and(|w| w.contains("earlier line")));
    let mut o = Oracle::new((136, 40));
    play(&mut o, &[user, start(0), limit()]);
    assert_eq!(o.lost_because(), None);
    assert_eq!(o.state_of(0), Some(State::Limit));
}

/// Session 0, prompted, has its limit line written and `ev` come right after it, before the app
/// can have read the line.
fn raced(ev: Ev) -> Oracle {
    let mut o = Oracle::new((136, 40));
    let steps = [start(0), hook(0, Ev::Prompt), Step::Wait(6_000)];
    play(&mut o, &steps);
    play(&mut o, &[limit(), hook(0, ev)]);
    o
}

/// The states session 0 may show besides its own.
fn also(o: &Oracle) -> Vec<State> {
    o.known().unwrap()[0].also.clone()
}

/// Hunt seed 890439: an event that comes before the app has read a limit line lands on the
/// state before the line, so until the line is read the screen may show that event's outcome,
/// and nothing else the oracle does not hold.
#[test]
fn an_event_before_a_limit_line_is_read_may_show_its_own_outcome() {
    let o = raced(Ev::IdleNote);
    assert_eq!(o.state_of(0), Some(State::Limit));
    assert_eq!(also(&o), [State::Working, State::Done]);
    // A stop-type failure gives Error, which only that event may show.
    assert_eq!(also(&raced(Ev::Fail)), [State::Working, State::Error]);
    assert_eq!(also(&raced(Ev::End)), [State::Working]);
}

#[test]
fn the_race_ends_when_the_limit_line_is_read_however_long_the_screen_follows() {
    let mut o = raced(Ev::IdleNote);
    o.slots[0].wait = 40;
    // The limit line and the event each took a tick of the window.
    for _ in 2..TRANSCRIPT_TICKS - 1 {
        tick(&mut o);
    }
    assert!(also(&o).contains(&State::Done));
    tick(&mut o);
    assert_eq!(also(&o), [State::Working]);
}

#[test]
fn an_event_after_a_limit_line_was_read_shows_no_other_state() {
    let mut o = raced(Ev::End);
    play(&mut o, &[Step::Wait(3_000), hook(0, Ev::IdleNote)]);
    assert_eq!(o.state_of(0), Some(State::Limit));
    assert_eq!(also(&o), []);
}

#[test]
fn an_event_after_a_prompt_or_error_line_races_nothing() {
    let user = Step::Transcript {
        slot: 0,
        line: Line::User,
    };
    let error = Step::Transcript {
        slot: 0,
        line: Line::Error,
    };
    for line in [user, error.clone()] {
        let mut o = Oracle::new((136, 40));
        let steps = [start(0), hook(0, Ev::Prompt), Step::Wait(6_000), line];
        play(&mut o, &steps);
        play(&mut o, &[hook(0, Ev::IdleNote)]);
        assert_eq!(also(&o), [State::Working], "{:?}", o.state_of(0));
    }
    // An error line after the limit line is the newer one, so the state before the limit line
    // is no longer what the app holds once it reads them.
    let mut o = raced(Ev::End);
    play(&mut o, &[error, hook(0, Ev::IdleNote)]);
    assert!(!also(&o).contains(&State::Done), "{:?}", also(&o));
}

#[test]
fn a_restart_or_a_clear_reads_the_limit_line_at_once() {
    for step in [Step::Restart, Step::Clear { slot: 0 }] {
        let mut o = raced(Ev::IdleNote);
        play(&mut o, std::slice::from_ref(&step));
        assert!(!also(&o).contains(&State::Done), "{step:?}: {:?}", also(&o));
    }
}
