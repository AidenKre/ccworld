//! Tests of what the oracle says about names, crowds and stray session files.

use super::tests::{hook, play, start};
use super::*;
use crate::rules::{Known, State};
use crate::steps::{Ev, FileKind, Line, Stray};

#[test]
fn a_clash_after_a_transcript_line_is_not_held_to_a_label() {
    let mut o = Oracle::new((136, 40));
    let twin = Step::Start { slot: 1, name: 0 };
    let line = Step::Transcript {
        slot: 0,
        line: Line::Tool,
    };
    play(&mut o, &[start(0), twin, line, Step::Wait(60_000)]);
    let known = o.known().unwrap();
    assert!(known.iter().all(|k| k.name == "harbour" && !k.firm()));
}

#[test]
fn odd_names_are_held_to_the_label_the_spec_gives() {
    let mut o = Oracle::new((136, 40));
    let steps = [
        Step::Start { slot: 0, name: 12 },
        Step::Start { slot: 1, name: 4 },
        Step::Start { slot: 2, name: 3 },
        Step::Wait(60_000),
    ];
    play(&mut o, &steps);
    let names: Vec<String> = o.known().unwrap().into_iter().map(|k| k.name).collect();
    assert_eq!(
        names,
        ["abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLM…", "?", "srv"]
    );
    assert_eq!(o.lost_because(), None);
}

#[test]
fn more_ships_than_the_picture_draws_are_counted_but_not_labelled() {
    let mut o = Oracle::new((136, 40));
    let mut steps: Vec<Step> = (0..13).map(start).collect();
    steps.push(Step::Wait(60_000));
    play(&mut o, &steps);
    let known = o.known().unwrap();
    assert_eq!(known.len(), 13);
    assert!(known.iter().all(|k| !k.firm() && !k.maybe));
    assert_eq!(o.lost_because(), None);
}

#[test]
fn nine_blocked_sessions_leave_one_without_a_berth() {
    let mut o = Oracle::new((136, 40));
    let mut steps: Vec<Step> = (0..9).map(start).collect();
    steps.extend((0..9).flat_map(|i| [hook(i, Ev::Prompt), hook(i, Ev::Permission)]));
    steps.push(Step::Wait(60_000));
    play(&mut o, &steps);
    let known = o.known().unwrap();
    assert!(known.iter().all(|k| k.state == State::Blocked && !k.firm()));
    steps = vec![hook(8, Ev::Resolve), Step::Wait(60_000)];
    play(&mut o, &steps);
    assert!(o.known().unwrap().iter().any(Known::firm));
}

/// An oracle after `steps` and a long wait.
fn settled(steps: &[Step]) -> Oracle {
    let mut o = Oracle::new((136, 40));
    play(&mut o, steps);
    play(&mut o, &[Step::Wait(60_000)]);
    o
}

fn stray(n: u8, shape: Stray) -> Step {
    Step::Stray { n, shape }
}

#[test]
fn a_whole_stray_file_is_a_ship_called_after_its_folder_and_a_skipped_one_is_not() {
    for shape in Stray::ALL {
        let o = settled(&[stray(1, shape)]);
        let known = o.known();
        let shows = matches!(shape, Stray::Exact | Stray::Link | Stray::Early10);
        if shape == Stray::Twin {
            assert!(o.lost_because().is_some());
        } else if shows {
            let known = known.unwrap();
            assert_eq!(known.len(), 1, "{shape:?}");
            assert_eq!(known[0].name, "stray1");
            assert_eq!(known[0].state, State::Idle);
            assert!(known[0].firm());
        } else {
            assert!(known.is_none(), "{shape:?}");
            assert_eq!(o.lost_because(), None);
        }
    }
}

#[test]
fn a_stray_ship_is_not_firm_until_the_app_has_found_it_and_leaves_when_its_file_is_replaced() {
    let mut o = Oracle::new((136, 40));
    play(&mut o, &[stray(0, Stray::Exact)]);
    assert!(o.known().unwrap()[0].maybe);
    play(&mut o, &[Step::Wait(60_000), stray(0, Stray::Dir)]);
    let known = o.known().unwrap();
    assert!(known[0].maybe && known[0].also.len() == 6);
    play(&mut o, &[Step::Wait(60_000)]);
    assert!(o.known().is_none());
}

#[test]
fn strays_count_with_the_slots_toward_a_crowd() {
    let mut steps: Vec<Step> = (0..10).map(start).collect();
    steps.extend([
        stray(0, Stray::Exact),
        stray(1, Stray::Link),
        stray(2, Stray::Exact),
    ]);
    let o = settled(&steps);
    assert_eq!(o.known().unwrap().len(), 13);
    assert!(o.known().unwrap().iter().all(|k| !k.firm()));
}

#[test]
fn a_start_is_the_arrival_of_a_ship_only_when_nobody_was_there() {
    let gone = |slot| Step::Gone { slot, crash: false };
    let mut o = Oracle::new((136, 40));
    assert_eq!(o.ships_moved(&start(0)), 1);
    play(&mut o, &[start(0)]);
    assert_eq!(o.ships_moved(&start(0)), 0);
    assert_eq!(o.ships_moved(&gone(0)), 1);
    assert_eq!(o.ships_moved(&gone(1)), 0);
    assert_eq!(o.ships_moved(&stray(0, Stray::Exact)), 1);
    assert_eq!(o.ships_moved(&stray(0, Stray::Dir)), 0);
    assert_eq!(o.ships_moved(&Step::Wait(100)), 0);
    // A `/clear` takes one ship away and brings one in, which is two moving at once.
    assert_eq!(o.ships_moved(&Step::Clear { slot: 0 }), 2);
    assert_eq!(o.ships_moved(&Step::Clear { slot: 1 }), 0);
    assert_eq!(o.ships_moved(&Step::Restart), 0);
    // A resize sails nobody (record 0055). The oracle only counts ships that come or go, so this
    // pins that count at 0; that the ships really snap is tested in `world/motion/resize_tests.rs`,
    // where the motion can be asked how many ships are underway after a resize.
    assert_eq!(o.ships_moved(&Step::Resize(204, 60)), 0);
    assert_eq!(o.ships_moved(&Step::Resize(136, 40)), 0);
}

#[test]
fn an_event_queued_before_a_step_back_in_time_outlives_the_start_that_follows() {
    let queued = hook(0, Ev::PermissionB);
    let o = settled(&[queued.clone(), Step::Jump(-1), start(0)]);
    assert!(o.lost_because().is_some_and(|w| w.contains("queued")));
    let o = settled(&[queued, Step::Wait(1_000), start(0)]);
    assert_eq!(o.lost_because(), None);
}
#[test]
fn a_label_a_mate_may_still_wear_is_told_by_the_states_the_mate_has_shown() {
    let mut o = Oracle::new((136, 40));
    let mate = |ev| Step::Hook { slot: 0, ev };
    let steps = [
        Step::Start { slot: 1, name: 2 },
        Step::Start { slot: 0, name: 2 },
        Step::Wait(200),
        mate(Ev::Stop),
        Step::Wait(465),
        Step::Transcript {
            slot: 0,
            line: Line::Error,
        },
    ];
    play(&mut o, &steps);
    let k = o.known().unwrap();
    assert_eq!(k[1].state, State::Idle);
    assert!(k[1].also.contains(&State::Done), "{:?}", k[1].also);
    assert!(k[1].also.contains(&State::Error), "{:?}", k[1].also);
}

#[test]
fn a_session_that_starts_again_at_once_may_still_be_shown_as_it_left() {
    let mut o = Oracle::new((136, 40));
    let steps = [
        start(0),
        Step::Wait(5_000),
        Step::Transcript {
            slot: 0,
            line: Line::Error,
        },
        Step::Wait(5_000),
        Step::File {
            slot: 0,
            kind: FileKind::Torn(0),
        },
        start(0),
    ];
    play(&mut o, &steps);
    let k = o.known().unwrap();
    assert_eq!(k[0].state, State::Idle);
    assert!(k[0].also.contains(&State::Error), "{:?}", k[0].also);
}
