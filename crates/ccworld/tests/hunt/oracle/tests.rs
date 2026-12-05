//! Tests of the oracle: what it follows, what it gives up on and why, and how long the
//! screen needs to catch up.

use super::*;

fn start(slot: u8) -> Step {
    Step::Start { slot, name: slot }
}

fn hook(slot: u8, ev: Ev) -> Step {
    Step::Hook { slot, ev }
}

fn after(oracle: &mut Oracle, steps: &[Step]) -> Option<Vec<(String, State, bool)>> {
    for s in steps {
        oracle.step(s);
    }
    for _ in 0..VANISH_TICKS {
        oracle.tick();
    }
    oracle.known().map(|k| {
        k.into_iter()
            .map(|k| (k.name, k.state, k.selected))
            .collect()
    })
}

fn state_after(steps: &[Step]) -> Option<State> {
    let mut o = Oracle::new((136, 40));
    let got = after(&mut o, &[start(0), hook(0, Ev::Prompt)])?;
    assert_eq!(got[0].1, State::Working);
    after(&mut o, steps).map(|k| k[0].1)
}

#[test]
fn follows_a_session_through_a_block_and_its_answer() {
    let mut o = Oracle::new((136, 40));
    let got = after(
        &mut o,
        &[start(0), hook(0, Ev::Prompt), hook(0, Ev::Question)],
    );
    assert_eq!(got, Some(vec![("harbour".into(), State::Blocked, true)]));
    let got = after(&mut o, &[hook(0, Ev::Resolve)]);
    assert_eq!(got, Some(vec![("harbour".into(), State::Working, true)]));
}

#[test]
fn follows_the_ways_a_turn_ends() {
    assert_eq!(state_after(&[hook(0, Ev::Stop)]), Some(State::Done));
    assert_eq!(state_after(&[hook(0, Ev::IdleNote)]), Some(State::Done));
    assert_eq!(state_after(&[hook(0, Ev::Fail)]), Some(State::Error));
    let blocked = [hook(0, Ev::Permission), hook(0, Ev::Stop)];
    assert_eq!(state_after(&blocked), Some(State::Done));
    let blocked = [hook(0, Ev::Plan), hook(0, Ev::Fail)];
    assert_eq!(state_after(&blocked), Some(State::Error));
    let again = [hook(0, Ev::Fail), hook(0, Ev::Prompt)];
    assert_eq!(state_after(&again), Some(State::Working));
    let restarted = [hook(0, Ev::Question), hook(0, Ev::Start)];
    assert_eq!(state_after(&restarted), Some(State::Idle));
    assert_eq!(state_after(&[hook(0, Ev::Junk(3))]), Some(State::Working));
}

#[test]
fn only_a_lone_session_is_selected() {
    let mut o = Oracle::new((136, 40));
    let steps = [start(0), start(2), hook(2, Ev::Prompt), hook(2, Ev::Plan)];
    let got = after(&mut o, &steps).unwrap();
    assert_eq!(
        got,
        [
            ("harbour".into(), State::Idle, false),
            ("lantern".into(), State::Blocked, false)
        ]
    );
}

#[test]
fn a_key_that_moves_the_selection_leaves_it_unknown() {
    for key in [Key::Tab, Key::Down, Key::Char('j'), Key::Char('h')] {
        let mut o = Oracle::new((136, 40));
        let got = after(&mut o, &[start(1), Step::Press(key)]).unwrap();
        assert_eq!(got, [("dockside".into(), State::Idle, false)], "{key:?}");
        assert_eq!(o.lost_because(), None);
    }
}

#[test]
fn a_key_that_does_nothing_leaves_the_selection_known() {
    for key in [Key::Esc, Key::Backspace, Key::Char('x'), Key::Char('港')] {
        let mut o = Oracle::new((136, 40));
        let got = after(&mut o, &[start(1), Step::Press(key)]).unwrap();
        assert_eq!(got, [("dockside".into(), State::Idle, true)], "{key:?}");
    }
}

#[test]
fn says_nothing_until_the_screen_has_had_time_to_follow() {
    let mut o = Oracle::new((136, 40));
    for (step, ticks) in [
        (start(0), START_TICKS),
        (hook(0, Ev::Prompt), HOOK_TICKS),
        (Step::Resize(150, 40), RESIZE_TICKS),
    ] {
        o.step(&step);
        for _ in 0..ticks - 1 {
            o.tick();
        }
        assert!(o.known().is_none(), "{step:?}");
        o.tick();
        assert!(o.known().is_some(), "{step:?}");
    }
}

#[test]
fn the_waits_cover_the_scans_the_app_makes() {
    use ccworld::app::run::TICK_MS;
    use ccworld::app::sources::{LIVENESS_MS_PROC, LIVENESS_MS_PS};
    use ccworld::world::motion::STARTUP_SAIL_MAX_MS;
    let ticks = |n: u32| u64::from(n) * TICK_MS;
    assert!(ticks(START_TICKS) > LIVENESS_MS_PROC + STARTUP_SAIL_MAX_MS);
    assert!(ticks(VANISH_TICKS) > LIVENESS_MS_PS);
}

#[test]
fn speaks_in_any_window_that_shows_the_picture_and_in_none_that_shows_a_notice() {
    let mut o = Oracle::new((135, 40));
    assert_eq!(after(&mut o, &[start(0)]), None);
    assert!(after(&mut o, &[Step::Resize(136, 40)]).is_some());
    assert_eq!(after(&mut o, &[Step::Resize(136, 39)]), None);
    assert!(after(&mut o, &[Step::Resize(190, 40)]).is_some());
    assert!(after(&mut o, &[Step::Resize(137, 70)]).is_some());
    assert_eq!(o.lost_because(), None);
}

#[test]
fn a_vanished_session_leaves_and_the_screen_gets_time_to_follow() {
    let mut o = Oracle::new((136, 40));
    assert!(after(&mut o, &[start(0), start(1)]).is_some());
    o.step(&Step::Gone {
        slot: 1,
        crash: true,
    });
    for _ in 0..VANISH_TICKS - 1 {
        o.tick();
    }
    assert!(o.known().is_none());
    o.tick();
    let got = o.known().unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].name, "harbour");
    // The last one gone leaves nothing to say.
    let gone = Step::Gone {
        slot: 0,
        crash: false,
    };
    assert_eq!(after(&mut o, &[gone]), None);
    assert_eq!(o.lost_because(), None);
}

#[test]
fn a_restart_may_take_another_name_but_not_one_in_use() {
    let mut o = Oracle::new((136, 40));
    let renamed = Step::Start { slot: 0, name: 1 };
    let got = after(&mut o, &[start(0), hook(0, Ev::Prompt), renamed]).unwrap();
    assert_eq!(got, [("dockside".into(), State::Idle, true)]);
    assert_eq!(o.lost_because(), None);
    let clash = Step::Start { slot: 1, name: 1 };
    assert_eq!(after(&mut o, &[clash]), None);
    assert_eq!(o.lost_because(), Some("two sessions share a name"));
}

#[test]
fn what_it_cannot_follow_ends_its_say_for_good_and_says_why() {
    let lost = [
        (Step::Press(Key::Char('r')), "a key may have opened"),
        (Step::Press(Key::Char('s')), "a key may have opened"),
        (Step::Press(Key::Enter), "a key may have opened"),
        (hook(0, Ev::Fail), "an event the state machine"),
        (hook(0, Ev::IdleNote), "an event the state machine"),
        (hook(2, Ev::Prompt), "an event came for a session"),
        (Step::Jump(5), "the clock jumped"),
        (Step::Start { slot: 0, name: 4 }, "a name the labels"),
        (Step::Start { slot: 3, name: 0 }, "beyond the plain three"),
        (
            Step::Gone {
                slot: 9,
                crash: false,
            },
            "beyond the plain three",
        ),
        (Step::Dir(DirMode::ReadOnly), "could not be written"),
        (Step::Dir(DirMode::IsFile), "could not be written"),
        (
            Step::File {
                slot: 0,
                kind: FileKind::Busy,
            },
            "status was rewritten",
        ),
        (
            Step::File {
                slot: 0,
                kind: FileKind::Torn(1),
            },
            "was damaged",
        ),
        (
            Step::Transcript {
                slot: 0,
                line: Line::Limit,
            },
            "an error, a limit",
        ),
    ];
    for (step, why) in lost {
        let mut o = Oracle::new((136, 40));
        assert!(after(&mut o, &[start(0), start(1)]).is_some());
        assert_eq!(after(&mut o, std::slice::from_ref(&step)), None, "{step:?}");
        assert_eq!(after(&mut o, &[Step::Wait(1_000)]), None);
        let said = o.lost_because().unwrap_or_default();
        assert!(said.contains(why), "{step:?}: {said}");
    }
}

#[test]
fn steps_that_change_nothing_it_tracks_are_followed() {
    let quiet = [
        Step::Wait(500),
        Step::Focus(true),
        Step::Tear { slot: 0 },
        Step::Hooks(false),
        Step::Dir(DirMode::Normal),
        Step::Transcript {
            slot: 0,
            line: Line::Tool,
        },
        Step::Transcript {
            slot: 0,
            line: Line::Huge(3),
        },
    ];
    let mut o = Oracle::new((136, 40));
    assert!(after(&mut o, &[start(0)]).is_some());
    assert!(after(&mut o, &quiet).is_some());
    assert_eq!(o.lost_because(), None);
}

#[test]
fn follows_what_the_app_does_with_events_out_of_turn() {
    let idle = |ev| state_in(&[], ev);
    assert_eq!(idle(Ev::SubStart), Some(State::Working));
    assert_eq!(idle(Ev::Compact), Some(State::Working));
    assert_eq!(idle(Ev::Resolve), Some(State::Working));
    assert_eq!(idle(Ev::SubStop), Some(State::Idle));
    assert_eq!(idle(Ev::End), Some(State::Idle));
    assert_eq!(idle(Ev::Question), Some(State::Blocked));
    assert_eq!(idle(Ev::Stop), Some(State::Done));
    assert_eq!(state_in(&[Ev::Stop], Ev::Stop), Some(State::Done));
    let blocked = |ev| state_in(&[Ev::Prompt, Ev::Plan], ev);
    for stays in [Ev::SubStart, Ev::SubStop, Ev::Compact, Ev::End] {
        assert_eq!(blocked(stays), Some(State::Blocked), "{stays:?}");
    }
    assert_eq!(state_in(&[Ev::Prompt], Ev::SubStop), Some(State::Working));
}

/// The state after the events `before` and then `ev` on one started session, if known.
fn state_in(before: &[Ev], ev: Ev) -> Option<State> {
    let mut steps = vec![start(1)];
    steps.extend(before.iter().map(|e| hook(1, *e)));
    steps.push(hook(1, ev));
    let mut o = Oracle::new((136, 40));
    after(&mut o, &steps).map(|k| k[0].1)
}

#[test]
fn a_hook_the_state_cannot_take_is_not_followed() {
    for steps in [
        vec![start(1), hook(1, Ev::Fail)],
        vec![
            start(1),
            hook(1, Ev::Prompt),
            hook(1, Ev::Stop),
            hook(1, Ev::IdleNote),
        ],
        vec![
            start(1),
            hook(1, Ev::Prompt),
            hook(1, Ev::Stop),
            hook(1, Ev::SubStart),
        ],
        vec![
            start(1),
            hook(1, Ev::Prompt),
            hook(1, Ev::Fail),
            hook(1, Ev::Resolve),
        ],
        vec![
            start(1),
            hook(1, Ev::Prompt),
            hook(1, Ev::Plan),
            hook(1, Ev::Prompt),
        ],
        vec![
            start(1),
            hook(1, Ev::Prompt),
            hook(1, Ev::Plan),
            hook(1, Ev::Question),
        ],
    ] {
        let mut o = Oracle::new((136, 40));
        assert_eq!(after(&mut o, &steps), None, "{steps:?}");
        assert!(o.lost_because().is_some());
    }
}

#[test]
fn with_no_session_there_is_nothing_to_say() {
    let mut o = Oracle::new((136, 40));
    assert_eq!(after(&mut o, &[Step::Wait(1_000)]), None);
    assert_eq!(o.lost_because(), None);
}
