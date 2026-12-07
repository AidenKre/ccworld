//! Tests of what the oracle says about the steps that reshape the files around a session.

use super::slot::FIND_TICKS;
use super::tests::{play, tick};
use super::*;
use crate::steps::{EvShape, Stray};

fn start() -> Step {
    Step::Start { slot: 0, name: 0 }
}

fn hook(ev: Ev) -> Step {
    Step::Hook { slot: 0, ev }
}

fn oracle_after(steps: &[Step]) -> Oracle {
    let mut o = Oracle::new((136, 40));
    for s in [start(), hook(Ev::Prompt)].iter().chain(steps) {
        o.step(s);
    }
    o
}

fn state_after(steps: &[Step]) -> Option<State> {
    let mut o = oracle_after(steps);
    for _ in 0..VANISH_TICKS {
        tick(&mut o);
    }
    o.known().map(|k| k[0].state)
}

fn events(shape: EvShape) -> Step {
    Step::Events { slot: 0, shape }
}

#[test]
fn only_a_stray_that_claims_a_slots_id_ends_the_oracle() {
    for shape in Stray::ALL {
        let lost = oracle_after(&[Step::Stray { n: 0, shape }]).lost_because();
        assert_eq!(lost.is_some(), shape == Stray::Twin, "{shape:?}");
    }
    let skipped = [Step::Stray {
        n: 0,
        shape: Stray::Oversize,
    }];
    assert_eq!(state_after(&skipped), Some(State::Working));
}

#[test]
fn event_files_rotated_or_removed_end_the_oracle_and_lines_do_not() {
    for shape in [EvShape::Rotate, EvShape::Delete] {
        assert!(oracle_after(&[events(shape)]).lost_because().is_some());
    }
    for shape in [EvShape::Line(4_096), EvShape::Bytes(vec![1, 2])] {
        assert_eq!(oracle_after(&[events(shape)]).lost_because(), None);
    }
}

#[test]
fn a_line_ends_a_torn_one_and_a_hostile_payload_after_a_tear_ends_the_oracle() {
    let tear = Step::Tear { slot: 0 };
    let healed = [tear.clone(), events(EvShape::Line(0)), hook(Ev::Permission)];
    assert_eq!(state_after(&healed), Some(State::Blocked));
    let lost = [tear.clone(), hook(Ev::Permission)];
    assert_eq!(state_after(&lost), Some(State::Working));
    assert!(
        oracle_after(&[tear, hook(Ev::Hostile(3))])
            .lost_because()
            .is_some()
    );
    assert_eq!(state_after(&[hook(Ev::Hostile(3))]), Some(State::Working));
}

#[test]
fn ageing_ends_the_oracle_for_a_live_session_only() {
    let age = Step::Age { slot: 0, secs: 5 };
    assert!(
        oracle_after(std::slice::from_ref(&age))
            .lost_because()
            .is_some()
    );
    let gone = [
        Step::Gone {
            slot: 0,
            crash: false,
        },
        age,
    ];
    assert_eq!(oracle_after(&gone).lost_because(), None);
    let quiet = [
        Step::Snapshot {
            slot: 0,
            text: String::new(),
        },
        Step::Zone(2),
    ];
    assert_eq!(oracle_after(&quiet).lost_because(), None);
}

#[test]
fn transcript_lines_that_may_end_a_turn_end_the_oracle_and_real_models_do_not() {
    let line = |line| Step::Transcript { slot: 0, line };
    for l in [Line::TurnEnd, Line::NoQuota, Line::Model(3)] {
        assert!(oracle_after(&[line(l)]).lost_because().is_some(), "{l:?}");
    }
    for m in 0..3 {
        assert_eq!(oracle_after(&[line(Line::Model(m))]).lost_because(), None);
    }
}

#[test]
fn a_stray_made_unreadable_after_the_app_read_it_keeps_its_ship() {
    let stray = |shape| Step::Stray { n: 0, shape };
    let mut o = oracle_after(&[stray(Stray::Exact)]);
    for _ in 0..FIND_TICKS {
        tick(&mut o);
    }
    o.step(&stray(Stray::Locked));
    for _ in 0..VANISH_TICKS {
        tick(&mut o);
    }
    assert_eq!(o.lost_because(), None);
    assert_eq!(o.known().map(|k| k.len()), Some(2));
    let early = oracle_after(&[stray(Stray::Exact), stray(Stray::Locked)]);
    assert!(early.lost_because().is_some());
    let never = oracle_after(&[stray(Stray::Locked)]);
    assert_eq!(never.lost_because(), None);
}

/// Hunt seed 880182: the app finds a crash only on its next liveness probe, so a restart in the
/// slot before then is the same session to it, and a start lost to a torn line leaves the old
/// state standing.
#[test]
fn a_restart_lost_to_a_tear_soon_after_a_crash_ends_the_oracle() {
    let crash = Step::Gone {
        slot: 0,
        crash: true,
    };
    let tear = Step::Tear { slot: 0 };
    let again = Step::Start { slot: 0, name: 2 };
    let soon = oracle_after(&[crash.clone(), tear.clone(), again.clone()]);
    assert!(soon.lost_because().is_some_and(|w| w.contains("torn")));
    let mut late = oracle_after(&[crash]);
    for _ in 0..VANISH_TICKS {
        tick(&mut late);
    }
    late.step(&tear);
    late.step(&again);
    assert_eq!(late.lost_because(), None);
    assert_eq!(late.state_of(0), Some(State::Idle));
}

/// Hunt seed 890219: after the clock stepped back between two events of a session, a restarted
/// app replays them in stamp order (R12, R17), where the live app took them as they came.
#[test]
fn a_restart_after_events_stamped_out_of_order_ends_the_oracle() {
    let mut o = Oracle::new((136, 40));
    play(
        &mut o,
        &[start(), hook(Ev::Prompt), Step::Jump(-1), start()],
    );
    assert_eq!(o.lost_because(), None);
    o.step(&Step::Restart);
    assert!(o.lost_because().is_some_and(|w| w.contains("order")));
    let mut calm = Oracle::new((136, 40));
    play(
        &mut calm,
        &[start(), hook(Ev::Prompt), Step::Jump(1), start()],
    );
    calm.step(&Step::Restart);
    assert_eq!(calm.lost_because(), None);
}
