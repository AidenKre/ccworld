//! Tests of what the oracle does with the terminal's own steps: raw bytes, resize storms,
//! faults and clicks, and of the time it gives a ship to sail in.

use super::tests::tick;
use super::*;
use crate::steps::{Ev, Fault, FocusMode};

fn start(slot: u8) -> Step {
    Step::Start { slot, name: slot }
}

fn bytes(text: &[u8]) -> Step {
    Step::Bytes {
        bytes: text.to_vec(),
        cut: 0,
    }
}

/// Plays `steps`, lets the screen catch up, and says what the oracle knows.
fn known_after(o: &mut Oracle, steps: &[Step]) -> Option<Vec<(String, State, bool)>> {
    for s in steps {
        o.step(s);
    }
    for _ in 0..VANISH_TICKS {
        tick(o);
    }
    o.known().map(|k| {
        k.into_iter()
            .map(|k| (k.name, k.state, k.selected))
            .collect()
    })
}

#[test]
fn bytes_that_cannot_press_a_dialog_key_only_leave_the_selection_unknown() {
    for text in [
        &b"\x1b[A"[..],
        b"jjkk",
        b"\x1b[200~ab\x1b[201~",
        "港🚢".as_bytes(),
    ] {
        let mut o = Oracle::new((136, 40));
        let got = known_after(&mut o, &[start(1), bytes(text)]).unwrap();
        assert_eq!(got, [("dockside".into(), State::Idle, false)], "{text:?}");
        assert_eq!(o.lost_because(), None);
    }
}

#[test]
fn bytes_that_may_press_a_dialog_key_or_click_a_notice_end_the_oracle_s_say() {
    for text in [
        &b"q"[..],
        b"r",
        b"s",
        b"\r",
        b"\n",
        b"\x03",
        b"\x1b]99;i=ccw-1:p=report;\x1b\\",
    ] {
        let mut o = Oracle::new((136, 40));
        o.step(&start(0));
        o.step(&bytes(text));
        assert!(
            o.lost_because()
                .is_some_and(|w| w.contains("raw bytes may have pressed")),
            "{text:?}"
        );
    }
}

#[test]
fn a_storm_leaves_the_last_size_and_a_click_ends_the_say() {
    let mut o = Oracle::new((136, 40));
    let storm = Step::Storm(vec![(200, 50), (10, 5), (150, 45)]);
    assert!(known_after(&mut o, &[start(0), storm]).is_some());
    assert_eq!(o.size, (150, 45));
    let mut o = Oracle::new((136, 40));
    assert!(known_after(&mut o, &[start(0), Step::Storm(vec![(200, 50), (10, 5)])]).is_none());
    o.step(&Step::Storm(vec![(10, 5), (136, 40)]));
    for _ in 0..VANISH_TICKS {
        tick(&mut o);
    }
    assert!(o.known().is_some());
    o.step(&Step::FocusSession(0));
    assert!(
        o.lost_because()
            .is_some_and(|w| w.contains("switched windows"))
    );
}

#[test]
fn a_fault_changes_nothing_the_oracle_knows() {
    let mut o = Oracle::new((136, 40));
    let steps = [
        start(0),
        Step::Fault(Fault::SwitchFails(true)),
        Step::Fault(Fault::NotifyFails(true)),
        Step::Fault(Fault::Remote("no socket".into())),
        Step::Fault(Fault::Focus(FocusMode::Never)),
        Step::Fault(Fault::Focus(FocusMode::Empty)),
        Step::Fault(Fault::TextScale),
    ];
    let got = known_after(&mut o, &steps).unwrap();
    assert_eq!(got, [("harbour".into(), State::Idle, true)]);
    assert_eq!(o.lost_because(), None);
}

#[test]
fn only_the_coarse_picture_is_spoken_for() {
    for (size, scaled, speaks) in [
        ((272, 80), true, false),
        ((272, 80), false, true),
        ((271, 80), true, true),
        ((272, 79), true, true),
        ((135, 40), true, false),
    ] {
        let mut o = Oracle::new(size);
        o.set_caps(ccworld_term::Caps { text_scale: scaled });
        assert_eq!(
            known_after(&mut o, &[start(0)]).is_some(),
            speaks,
            "{size:?} {scaled}"
        );
    }
}

#[test]
fn a_focus_answer_naming_every_window_may_anchor_a_finished_ship() {
    let mut o = Oracle::new((136, 40));
    o.step(&start(0));
    o.step(&Step::Fault(Fault::Focus(FocusMode::Own)));
    assert!(
        o.lost_because()
            .is_some_and(|w| w.contains("anchored a finished ship"))
    );
}

#[test]
fn an_error_line_after_a_torn_one_is_lost_to_the_glue() {
    let mut o = Oracle::new((136, 40));
    o.step(&start(0));
    let torn = Line::Torn(0);
    o.step(&Step::Transcript {
        slot: 0,
        line: torn,
    });
    assert_eq!(o.lost_because(), None);
    o.step(&Step::Transcript {
        slot: 0,
        line: Line::Error,
    });
    assert!(o.lost_because().is_some_and(|w| w.contains("torn")));
}

/// Ticks after `step` until the only session is firm, up to `limit`; `None` if it never is.
fn ticks_until_firm(o: &mut Oracle, step: &Step, limit: u32) -> Option<u32> {
    o.step(step);
    (1..=limit).find(|_| {
        tick(o);
        o.known().is_some_and(|k| k.iter().all(Known::firm))
    })
}

fn quiet(o: &mut Oracle, ticks: u32) {
    for _ in 0..ticks {
        tick(o);
    }
}

#[test]
fn a_ship_first_seen_in_a_window_too_small_has_time_to_sail_in_when_it_grows() {
    let mut o = Oracle::new((60, 20));
    o.step(&start(0));
    quiet(&mut o, START_TICKS + 5);
    let grow = Step::Resize(136, 40);
    assert_eq!(ticks_until_firm(&mut o, &grow, 40), Some(SAIL_TICKS));
    quiet(&mut o, 200);
    assert!(o.known().is_some_and(|k| k.iter().all(Known::firm)));
}

#[test]
fn a_ship_drawn_before_gets_only_the_resize_tick_when_the_window_grows_back() {
    let mut o = Oracle::new((136, 40));
    o.step(&start(0));
    quiet(&mut o, START_TICKS + SAIL_TICKS);
    o.step(&Step::Resize(60, 20));
    quiet(&mut o, 50);
    let grow = Step::Resize(136, 40);
    assert_eq!(ticks_until_firm(&mut o, &grow, 40), Some(RESIZE_TICKS));
}

#[test]
fn a_ship_drawn_for_a_few_ticks_only_has_the_rest_of_its_sail_in() {
    let mut o = Oracle::new((60, 20));
    o.step(&start(0));
    quiet(&mut o, START_TICKS + 5);
    o.step(&Step::Resize(136, 40));
    quiet(&mut o, 3);
    o.step(&Step::Resize(60, 20));
    quiet(&mut o, 50);
    let grow = Step::Resize(136, 40);
    assert_eq!(ticks_until_firm(&mut o, &grow, 40), Some(SAIL_TICKS - 3));
}

/// Hunt seed 881578: the app finds a session on a file scan once a second, so ticks just after
/// the start, before the window shrank, may have drawn nothing of it.
#[test]
fn a_ship_the_app_may_not_have_found_before_the_window_shrank_sails_in_whole() {
    let mut o = Oracle::new((136, 40));
    o.step(&start(0));
    quiet(&mut o, 3);
    o.step(&Step::Resize(60, 20));
    quiet(&mut o, 50);
    let grow = Step::Resize(136, 40);
    assert_eq!(ticks_until_firm(&mut o, &grow, 40), Some(SAIL_TICKS));
}

#[test]
fn a_storm_that_ends_in_a_fitting_window_gives_the_same_time_to_sail_in() {
    let mut o = Oracle::new((60, 20));
    o.step(&start(0));
    quiet(&mut o, START_TICKS + 5);
    let storm = Step::Storm(vec![(80, 30), (136, 40)]);
    assert_eq!(ticks_until_firm(&mut o, &storm, 40), Some(SAIL_TICKS));
}

#[test]
fn a_window_that_stays_too_small_never_speaks() {
    let mut o = Oracle::new((136, 40));
    o.step(&start(0));
    quiet(&mut o, START_TICKS + SAIL_TICKS);
    o.step(&Step::Resize(60, 20));
    o.step(&Step::Resize(100, 30));
    assert!(o.known().is_none());
}

#[test]
fn a_ship_the_cap_may_have_hidden_is_given_the_time_to_sail_in() {
    // `n` sessions at anchor, then the first goes to work: with thirteen it was one the cap of
    // twelve may have hidden, and working it surely has a place, so it sails in.
    let settles_after = |n: u8| {
        let mut o = Oracle::new((136, 40));
        let starts: Vec<Step> = (0..n).map(start).collect();
        known_after(&mut o, &starts);
        o.step(&Step::Hook {
            slot: 0,
            ev: Ev::Prompt,
        });
        (1..60).find(|_| {
            tick(&mut o);
            o.known().is_some_and(|k| k[0].settled)
        })
    };
    assert_eq!(settles_after(12), Some(HOOK_TICKS));
    assert_eq!(settles_after(13), Some(HOOK_TICKS + SAIL_TICKS));
}
