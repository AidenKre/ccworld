//! Tests of what the oracle does with the terminal's own steps: raw bytes, resize storms,
//! faults and clicks.

use super::tests::tick;
use super::*;
use crate::steps::{Fault, FocusMode};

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
