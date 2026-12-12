//! Tests that a countdown in the top bar costs the loop nothing: no wake-up of its own, no
//! frame while the picture is out of sight, and one digit of change a second between ticks.

use super::*;
use crate::claude::statusline_input::StatuslineSnapshot;
use crate::model::types::{Usage, UsageWindow};
use crate::statusline::encode_snapshot;

/// A rig whose one session reports the five-hour window `five_s` and the seven-day window
/// `seven_s` seconds from the start of the run, if they are given.
fn rig_with(name: &str, five_s: Option<u64>, seven_s: Option<u64>) -> Rig {
    let r = rig(name);
    r.session(11, "a");
    r.hooks();
    let window = |after_s| UsageWindow {
        used_pct: 30,
        resets_at_s: START / 1000 + after_s,
    };
    let snap = StatuslineSnapshot {
        session_id: "a".into(),
        ts_ms: START,
        usage: Usage {
            five_hour: five_s.map(window),
            seven_day: seven_s.map(window),
        },
    };
    r.dir
        .write("state/statusline/a.json", &encode_snapshot(&snap));
    r
}

/// Runs `ticks` ticks of a rig; the terminal.
fn played(r: &Rig, ticks: u64, shape: impl FnOnce(&mut Term)) -> Term {
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    shape(&mut term);
    r.run(&mut app, &mut src, &mut term, ticks).unwrap();
    term
}

/// How many characters of `a` and `b` differ at the same place.
fn differing(a: &str, b: &str) -> usize {
    assert_eq!(a.chars().count(), b.chars().count(), "{a} / {b}");
    a.chars().zip(b.chars()).filter(|(x, y)| x != y).count()
}

#[test]
fn a_countdown_adds_no_wake_up_to_the_loop() {
    let want: Vec<u64> = [0].into_iter().chain([200; 49]).collect();
    for (name, five, seven) in [
        ("none", None, None),
        ("under-48h", Some(3_600), Some(47 * 3_600)),
        ("over-48h", None, Some(5 * 86_400)),
        ("seconds-left", Some(20), None),
        ("past", Some(0), None),
    ] {
        let term = played(&rig_with(name, five, seven), 50, |_| {});
        assert_eq!(term.waits, want, "{name}");
        assert_eq!(term.fake.frames.len(), 50, "{name}");
    }
}

#[test]
fn the_bar_counts_down_one_second_every_five_ticks_and_nothing_else_in_it_moves() {
    let term = played(
        &rig_with("count", Some(100), Some(3 * 86_400 + 1_800)),
        16,
        |_| {},
    );
    let rows: Vec<String> = term.fake.frames.iter().map(row0).collect();
    assert!(
        rows[0].contains("(1m 40s)") && rows[0].contains("(3d 0h)"),
        "{}",
        rows[0]
    );
    for (i, row) in rows.iter().enumerate() {
        let left = format!("(1m {:02}s)", 40 - i / 5);
        assert!(row.contains(&left), "{i}: {row}");
    }
    for (i, pair) in rows.windows(2).enumerate() {
        let moved = differing(&pair[0], &pair[1]);
        // Frame i + 1 is the one in which the second changes when i + 1 is a multiple of 5.
        let digits = if (i + 1) % 5 == 0 { 1..=2 } else { 0..=0 };
        assert!(
            digits.contains(&moved),
            "{moved}: {} / {}",
            pair[0],
            pair[1]
        );
    }
}

#[test]
fn nothing_is_drawn_while_the_picture_is_out_of_sight_however_short_the_time_left() {
    let r = rig_with("hidden", Some(20), None);
    let term = played(&r, 4, |t| {
        t.fake.inputs.push_back(vec![]);
        t.fake
            .inputs
            .push_back(vec![Input::FocusLost, Input::Visibility { hidden: true }]);
    });
    let at: Vec<u64> = term.presented_at.iter().map(|t| t - START).collect();
    assert_eq!(at, [0], "{:?}", term.waits);
    assert!(term.waits.iter().all(|w| *w <= 200), "{:?}", term.waits);
}

#[test]
fn a_countdown_does_not_move_the_animation_clock() {
    let r = rig_with("anim", Some(100), None);
    let none = rig_with("anim-none", None, None);
    let (mut a, mut src_a, mut term_a) = (r.app(), r.sources(), r.term());
    let (mut b, mut src_b, mut term_b) = (none.app(), none.sources(), none.term());
    r.run(&mut a, &mut src_a, &mut term_a, 10).unwrap();
    none.run(&mut b, &mut src_b, &mut term_b, 10).unwrap();
    assert_eq!((a.anim_ms, a.anim_at_ms), (b.anim_ms, b.anim_at_ms));
    assert_eq!(a.snow_ms, b.snow_ms);
}
