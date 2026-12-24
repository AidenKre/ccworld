//! Tests of the coverage counts and the rarely-reached list.

use super::*;
use crate::steps::{DirMode, Ev, EvShape, Fault, FileKind, Line, Stray};
use ccworld_term::Key;

fn one_of_each() -> Vec<Step> {
    vec![
        Step::Start { slot: 0, name: 0 },
        Step::Hook {
            slot: 0,
            ev: Ev::Stop,
        },
        Step::File {
            slot: 0,
            kind: FileKind::Busy,
        },
        Step::Transcript {
            slot: 0,
            line: Line::User,
        },
        Step::Gone {
            slot: 0,
            crash: false,
        },
        Step::Tear { slot: 0 },
        Step::Wait(1),
        Step::Jump(-1),
        Step::Press(Key::Tab),
        Step::Focus(true),
        Step::Resize(1, 1),
        Step::Hooks(true),
        Step::Dir(DirMode::Normal),
        Step::Stray {
            n: 0,
            shape: Stray::Oversize,
        },
        Step::Events {
            slot: 0,
            shape: EvShape::Delete,
        },
        Step::Age { slot: 0, secs: 1 },
        Step::Snapshot {
            slot: 0,
            text: String::new(),
        },
        Step::Zone(0),
        Step::Bytes {
            bytes: Vec::new(),
            cut: 0,
        },
        Step::Storm(Vec::new()),
        Step::Fault(Fault::PresentFails),
        Step::FocusSession(0),
        Step::Restart,
        Step::Clear { slot: 0 },
    ]
}

#[test]
fn every_kind_of_step_has_a_row_in_the_table() {
    let kinds: Vec<&str> = one_of_each().iter().map(step_kind).collect();
    assert_eq!(kinds, STEP_KINDS);
}

#[test]
fn a_window_is_small_picture_or_fine() {
    assert_eq!(size_class(135, 40), "small");
    assert_eq!(size_class(136, 39), "small");
    assert_eq!(size_class(136, 40), "picture");
    assert_eq!(size_class(271, 80), "picture");
    assert_eq!(size_class(272, 79), "picture");
    assert_eq!(size_class(272, 80), "fine");
}

#[test]
fn hits_add_up_and_merge() {
    let mut a = Cover::default();
    assert!(a.is_empty());
    a.hit("step", "Wait");
    a.hit("step", "Wait");
    let mut b = Cover::default();
    b.hit("step", "Wait");
    b.hit("motif", "Twin");
    let sum = a.plus(b);
    assert_eq!(sum.count("step", "Wait"), 3);
    assert_eq!(sum.count("motif", "Twin"), 1);
    assert_eq!(sum.count("motif", "Crowd"), 0);
    assert!(!sum.is_empty());
}

#[test]
fn nothing_counted_says_nothing() {
    assert_eq!(Cover::default().lines(), "");
}

#[test]
fn a_row_under_the_floor_is_listed_as_rarely_reached() {
    let mut c = Cover::default();
    for _ in 0..RARE {
        c.hit("step", "Wait");
    }
    for _ in 0..RARE - 1 {
        c.hit("step", "Jump");
    }
    let said = c.lines();
    assert!(said.starts_with("coverage:\n"), "{said}");
    assert!(said.contains("  step: Start=0 Hook=0"), "{said}");
    let rare = said.lines().last().unwrap_or("");
    assert!(rare.starts_with("rarely reached (under 20): "), "{rare}");
    assert!(rare.contains("step Jump=19"), "{rare}");
    assert!(!rare.contains("step Wait="), "{rare}");
    assert!(rare.contains("transition Working>Idle=0"), "{rare}");
    assert!(!rare.contains("Working>Working"), "{rare}");
    assert!(rare.contains("motif Overlay=0"), "{rare}");
}

#[test]
fn a_table_with_every_row_reached_says_none() {
    let mut c = Cover::default();
    for (kind, names) in universe() {
        for name in names {
            for _ in 0..RARE {
                c.hit(kind, &name);
            }
        }
    }
    assert!(
        c.lines().ends_with("rarely reached (under 20): none\n"),
        "{}",
        c.lines()
    );
}

#[test]
fn the_table_has_forty_two_moves_between_seven_states() {
    let table = universe();
    let moves = table.iter().find(|(k, _)| *k == "transition");
    assert_eq!(moves.map(|(_, n)| n.len()), Some(42));
    let motifs = table.iter().find(|(k, _)| *k == "motif");
    assert_eq!(motifs.map(|(_, n)| n.len()), Some(MOTIFS.len()));
}

#[test]
fn a_tick_counts_what_it_entered_and_not_what_it_stayed_in() {
    let (mut seen, mut c) = (Seen::default(), Cover::default());
    let idle = vec![Some(State::Idle), None];
    seen.observe(&mut c, &idle, (false, false), (136, 40));
    seen.observe(&mut c, &idle, (false, false), (136, 40));
    assert_eq!(c.count("state", "Idle"), 1);
    assert_eq!(c.count("size", "picture"), 1);
    let blocked = vec![Some(State::Blocked), Some(State::Working)];
    seen.observe(&mut c, &blocked, (true, true), (100, 30));
    seen.observe(&mut c, &blocked, (true, true), (100, 30));
    assert_eq!(c.count("state", "Blocked"), 1);
    assert_eq!(c.count("state", "Working"), 1);
    assert_eq!(c.count("transition", "Idle>Blocked"), 1);
    assert_eq!(c.count("transition", "Working>Working"), 0);
    assert_eq!(c.count("overlay", "settings"), 1);
    assert_eq!(c.count("overlay", "flash"), 1);
    assert_eq!(c.count("size", "small"), 1);
    seen.observe(&mut c, &blocked, (false, false), (100, 30));
    seen.observe(&mut c, &blocked, (true, false), (300, 90));
    assert_eq!(c.count("overlay", "settings"), 2);
    assert_eq!(c.count("overlay", "flash"), 1);
    assert_eq!(c.count("size", "fine"), 1);
    let gone = vec![None, None];
    seen.observe(&mut c, &gone, (false, false), (300, 90));
    seen.observe(&mut c, &idle, (false, false), (300, 90));
    assert_eq!(c.count("state", "Idle"), 2);
    assert_eq!(c.count("transition", "Blocked>Idle"), 0);
}

#[test]
fn drawing_a_run_counts_its_steps_and_motif_and_the_report_prints_them() {
    use crate::case::take_judged;
    use crate::run::find_with;
    use crate::steps::{Profile, drawn};
    let profile = Profile {
        steps: 8,
        wait: 600,
        huge: 16,
    };
    take_judged();
    let mut motifs = 0;
    let mut waits = 0;
    for seed in 0..40 {
        let (steps, motif) = drawn(seed, profile);
        motifs += u64::from(motif.is_some());
        waits += steps.iter().filter(|s| matches!(s, Step::Wait(_))).count() as u64;
        assert!(find_with(seed, profile, &|_| None).is_none());
    }
    let judged = take_judged();
    assert_eq!(judged.cover.count("step", "Wait"), waits);
    let counted: u64 = MOTIFS
        .iter()
        .map(|m| judged.cover.count("motif", &format!("{m:?}")))
        .sum();
    assert_eq!(counted, motifs);
    assert!(motifs > 0 && waits > 0);
    assert!(judged.cover.lines().contains("  step: Start="));
}
