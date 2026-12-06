//! Tests of the oracle: what it follows, what it gives up on and why, and how long the
//! screen needs to catch up.

use super::*;

pub(super) fn start(slot: u8) -> Step {
    Step::Start { slot, name: slot }
}

pub(super) fn hook(slot: u8, ev: Ev) -> Step {
    Step::Hook { slot, ev }
}

/// One tick later.
pub(super) fn tick(o: &mut Oracle) -> bool {
    let at = o.now + TICK_MS;
    o.tick(at)
}

/// Carries out `steps` as the run does: a step, then its ticks.
pub(super) fn play(o: &mut Oracle, steps: &[Step]) {
    for s in steps {
        o.step(s);
        match *s {
            Step::Wait(ms) => {
                for _ in 0..ms / 200 {
                    tick(o);
                }
            }
            Step::Jump(secs) => {
                let at = u64::try_from(i64::try_from(o.now).unwrap() + i64::from(secs) * 1_000);
                o.tick(at.unwrap());
            }
            _ => {
                tick(o);
            }
        }
    }
}

/// The sessions after `steps` and enough quiet ticks for every window to close.
pub(super) fn after(o: &mut Oracle, steps: &[Step]) -> Option<Vec<(String, State, bool)>> {
    play(o, steps);
    for _ in 0..VANISH_TICKS {
        tick(o);
    }
    o.known().map(|k| {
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

/// The one entry the oracle has for the session in slot 0.
fn only(o: &Oracle) -> Known {
    let mut known = o.known().expect("the oracle speaks");
    assert_eq!(known.len(), 1);
    known.remove(0)
}

#[test]
fn a_session_is_not_firm_until_the_screen_has_had_time_to_follow() {
    let mut o = Oracle::new((136, 40));
    for (step, ticks) in [
        (start(0), START_TICKS),
        (hook(0, Ev::Prompt), HOOK_TICKS),
        (Step::Resize(150, 40), RESIZE_TICKS),
    ] {
        o.step(&step);
        for _ in 0..ticks - 1 {
            tick(&mut o);
        }
        assert!(!only(&o).firm(), "{step:?}");
        tick(&mut o);
        assert!(only(&o).firm(), "{step:?}");
    }
}

#[test]
fn a_session_on_the_way_may_show_the_state_it_left_and_may_not_be_there_yet() {
    let mut o = Oracle::new((136, 40));
    o.step(&start(0));
    let k = only(&o);
    assert!(k.maybe && !k.settled);
    play(&mut o, &[Step::Wait(START_TICKS * 200)]);
    play(&mut o, &[hook(0, Ev::Prompt)]);
    let k = only(&o);
    assert_eq!(
        (k.state, k.also.clone()),
        (State::Working, vec![State::Idle])
    );
    assert!(!k.maybe && !k.settled);
    assert_eq!(o.lost_because(), None);
}

#[test]
fn the_waits_cover_the_scans_the_app_makes() {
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
fn a_vanished_session_may_stay_a_while_and_then_leaves() {
    let mut o = Oracle::new((136, 40));
    assert!(after(&mut o, &[start(0), start(1)]).is_some());
    o.step(&Step::Gone {
        slot: 1,
        crash: true,
    });
    for _ in 0..VANISH_TICKS - 1 {
        tick(&mut o);
    }
    let known = o.known().unwrap();
    assert_eq!(known.len(), 2);
    assert!(known[1].maybe && known[1].also.len() == 5);
    tick(&mut o);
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
fn a_restart_may_take_another_name_and_a_shared_name_is_numbered() {
    let mut o = Oracle::new((136, 40));
    let renamed = Step::Start { slot: 0, name: 1 };
    let got = after(&mut o, &[start(0), hook(0, Ev::Prompt), renamed]).unwrap();
    assert_eq!(got, [("dockside".into(), State::Idle, true)]);
    assert_eq!(o.lost_because(), None);
    let clash = Step::Start { slot: 1, name: 1 };
    let got = after(&mut o, &[clash]).unwrap();
    assert_eq!(got[0].0, "dockside");
    assert_eq!(got[1].0, "dockside 2");
    assert_eq!(o.lost_because(), None);
}

#[test]
fn a_renamed_restart_leaves_the_old_name_on_the_screen_for_a_while() {
    let mut o = Oracle::new((136, 40));
    play(&mut o, &[start(0), Step::Wait(START_TICKS * 200)]);
    o.step(&Step::Start { slot: 0, name: 1 });
    let known = o.known().unwrap();
    let names: Vec<&str> = known.iter().map(|k| k.name.as_str()).collect();
    assert_eq!(names, ["dockside", "harbour"]);
    assert!(known[1].maybe);
}

#[test]
fn what_it_cannot_follow_ends_its_say_for_good_and_says_why() {
    let lost = [
        (Step::Press(Key::Char('r')), "a key may have opened"),
        (Step::Press(Key::Enter), "a key switched"),
        (Step::Start { slot: 0, name: 100 }, "a name the labels"),
        (Step::Start { slot: 16, name: 0 }, "beyond the sixteen"),
        (
            Step::Gone {
                slot: 17,
                crash: false,
            },
            "beyond the sixteen",
        ),
        (hook(17, Ev::Prompt), "not there"),
        (Step::Dir(DirMode::ReadOnly), "could not be written"),
        (Step::Dir(DirMode::IsFile), "could not be written"),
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
        Step::Transcript {
            slot: 0,
            line: Line::Compact,
        },
        Step::Jump(5),
        Step::Jump(-3),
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
    assert_eq!(idle(Ev::Fail), Some(State::Error));
    assert_eq!(idle(Ev::IdleNote), Some(State::Idle));
    assert_eq!(state_in(&[Ev::Stop], Ev::Stop), Some(State::Done));
    assert_eq!(state_in(&[Ev::Stop], Ev::SubStart), Some(State::Working));
    assert_eq!(state_in(&[Ev::Stop], Ev::IdleNote), Some(State::Done));
    assert_eq!(state_in(&[Ev::Fail], Ev::Resolve), Some(State::Working));
    assert_eq!(state_in(&[Ev::Fail], Ev::Stop), Some(State::Done));
    let blocked = |ev| state_in(&[Ev::Prompt, Ev::Plan], ev);
    for stays in [
        Ev::SubStart,
        Ev::SubStop,
        Ev::Compact,
        Ev::End,
        Ev::IdleNote,
        Ev::Question,
    ] {
        assert_eq!(blocked(stays), Some(State::Blocked), "{stays:?}");
    }
    assert_eq!(blocked(Ev::Prompt), Some(State::Working));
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
fn a_plan_limit_holds_a_session_through_the_hooks_that_leave_it_limited() {
    for steps in [
        vec![start(1), hook(1, Ev::Prompt), hook(1, Ev::Stop)],
        vec![start(1), hook(1, Ev::Prompt)],
    ] {
        let mut o = Oracle::new((136, 40));
        assert!(after(&mut o, &steps).is_some());
        assert_eq!(o.lost_because(), None);
    }
    // A plan limit holds the session through every one of these but a prompt, whether or not the
    // app has read the line yet (R14).
    for (ev, held) in [
        (Ev::Prompt, State::Working),
        (Ev::Stop, State::Limit),
        (Ev::Resume, State::Limit),
        (Ev::Fail, State::Limit),
        (Ev::SubStart, State::Limit),
    ] {
        let mut o = Oracle::new((136, 40));
        let limit = Step::Transcript {
            slot: 1,
            line: Line::Limit,
        };
        let got = after(&mut o, &[start(1), limit, hook(1, ev)]);
        assert_eq!(got.map(|k| k[0].1), Some(held), "{ev:?}");
        assert_eq!(o.lost_because(), None, "{ev:?}");
    }
}

fn line(slot: u8, line: Line) -> Step {
    Step::Transcript { slot, line }
}

/// The state of session 1 after its turn runs and then `steps`, if known.
fn running_then(steps: &[Step]) -> Option<State> {
    let mut all = vec![start(1), hook(1, Ev::Prompt)];
    all.extend_from_slice(steps);
    let mut o = Oracle::new((136, 40));
    after(&mut o, &all).map(|k| k[0].1)
}

#[test]
fn a_transcript_error_makes_the_session_an_error() {
    let error = line(1, Line::Error);
    let working = running_then(std::slice::from_ref(&error));
    assert_eq!(working, Some(State::Error), "a working session");
    let done = [hook(1, Ev::Stop), error.clone()];
    assert_eq!(running_then(&done), Some(State::Error), "a done session");
    let again = [error.clone(), error.clone()];
    assert_eq!(running_then(&again), Some(State::Error), "a second error");
    let mut o = Oracle::new((136, 40));
    let idle = after(&mut o, &[start(1), error]);
    assert_eq!(idle.map(|k| k[0].1), Some(State::Error), "an idle session");
}

#[test]
fn the_screen_is_held_to_a_transcript_line_only_after_the_file_scan() {
    for what in [Line::Error, Line::Limit] {
        let mut o = Oracle::new((136, 40));
        let _ = after(&mut o, &[start(1)]);
        o.step(&line(1, what));
        for _ in 0..TRANSCRIPT_TICKS - 1 {
            tick(&mut o);
        }
        let k = o.known().unwrap();
        assert!(!k[0].firm() && k[0].also == [State::Idle], "{what:?}");
        tick(&mut o);
        assert!(o.known().unwrap()[0].firm(), "{what:?}");
    }
}

#[test]
fn a_transcript_error_behind_a_prompt_or_for_no_session_ends_its_say() {
    for steps in [
        vec![start(1), hook(1, Ev::Question), line(1, Line::Error)],
        vec![start(1), line(0, Line::Error)],
    ] {
        let mut o = Oracle::new((136, 40));
        assert_eq!(after(&mut o, &steps), None, "{steps:?}");
        assert!(o.lost_because().is_some(), "{steps:?}");
    }
}

#[test]
fn with_no_session_there_is_nothing_to_say() {
    let mut o = Oracle::new((136, 40));
    assert_eq!(after(&mut o, &[Step::Wait(1_000)]), None);
    assert_eq!(o.lost_because(), None);
}

fn user_line(slot: u8) -> Step {
    Step::Transcript {
        slot,
        line: Line::User,
    }
}

#[test]
fn a_prompt_line_answers_an_open_prompt_and_leaves_other_states_alone() {
    for ask in [Ev::Permission, Ev::Question, Ev::Plan] {
        let got = state_after(&[hook(0, ask), user_line(0)]);
        assert_eq!(got, Some(State::Working), "{ask:?}");
    }
    assert_eq!(state_after(&[user_line(0)]), Some(State::Working));
    let done = [hook(0, Ev::Stop), user_line(0)];
    assert_eq!(state_after(&done), Some(State::Done));
}

#[test]
fn a_prompt_line_for_an_errored_or_limited_session_is_not_said_plainly() {
    let mut o = Oracle::new((136, 40));
    assert!(after(&mut o, &[start(0), hook(0, Ev::Prompt), hook(0, Ev::Fail)]).is_some());
    o.step(&user_line(0));
    assert!(
        o.lost_because()
            .is_some_and(|w| w.contains("error or a limit"))
    );
}

#[test]
fn a_prompt_line_for_a_session_that_is_not_there_changes_nothing() {
    let mut o = Oracle::new((136, 40));
    o.step(&user_line(2));
    assert_eq!(o.lost_because(), None);
}

#[test]
fn a_torn_event_line_swallows_the_next_event_of_its_slot_only() {
    let mut o = Oracle::new((136, 40));
    let steps = [
        start(0),
        start(1),
        Step::Tear { slot: 0 },
        hook(0, Ev::Permission),
        hook(1, Ev::Permission),
    ];
    let got = after(&mut o, &steps).unwrap();
    assert_eq!(got[0].1, State::Idle);
    assert_eq!(got[1].1, State::Blocked);
    let got = after(&mut o, &[hook(0, Ev::Permission)]).unwrap();
    assert_eq!(got[0].1, State::Blocked);
}

#[test]
fn a_torn_line_before_a_restart_loses_the_oracle_but_not_before_a_first_start() {
    let mut o = Oracle::new((136, 40));
    assert!(after(&mut o, &[Step::Tear { slot: 0 }, start(0)]).is_some());
    assert_eq!(o.lost_because(), None);
    o.step(&Step::Tear { slot: 0 });
    o.step(&start(0));
    assert!(o.lost_because().is_some_and(|w| w.contains("torn line")));
}
