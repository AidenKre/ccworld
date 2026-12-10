//! Tests of when the oracle says the sea ice moved.

use ccworld_term::Key;

use super::super::payload::LIMIT_RESETS_S;
use super::tests::play;
use super::*;

/// Seconds the run's clock reads long after the tests end.
const LATER: u64 = LIMIT_RESETS_S + 100_000;

/// A snapshot of slot 0's session stamped `ts`, with a five-hour window of `pct` percent that
/// resets at `resets` seconds.
fn snap(ts: u64, pct: u32, resets: u64) -> Step {
    Step::Snapshot {
        slot: 0,
        text: format!(
            r#"{{"v":1,"ts":{ts},"session":"5e55a0a1-7c3b-4d2e-9f00-000000000000","five_hour":{{"pct":{pct},"resets_at":{resets}}}}}"#
        ),
    }
}

/// Plays `steps` one at a time and says whether the ice moved after each.
fn moves(o: &mut Oracle, steps: &[Step]) -> Vec<bool> {
    steps
        .iter()
        .map(|s| {
            play(o, std::slice::from_ref(s));
            o.ice_moved()
        })
        .collect()
}

/// A fresh oracle whose ice starts to form at once, so every percent of usage shows.
fn from_zero() -> Oracle {
    let mut o = fresh();
    o.prefs.ice_start = 0;
    o
}

fn fresh() -> Oracle {
    let mut o = Oracle::new((136, 40));
    assert!(!o.ice_moved(), "the first look has nothing to compare");
    o
}

#[test]
fn a_snapshot_that_raises_the_ice_moves_it_once() {
    let mut o = fresh();
    let said = moves(
        &mut o,
        &[snap(1, 101, LATER), snap(2, 101, LATER), snap(3, 40, LATER)],
    );
    assert_eq!(said, [true, false, true]);
}

#[test]
fn a_snapshot_the_app_cannot_read_leaves_the_ice_alone() {
    let mut o = from_zero();
    let bad = |text: &str| Step::Snapshot {
        slot: 0,
        text: text.to_string(),
    };
    let said = moves(
        &mut o,
        &[
            bad("not json"),
            bad(r#"{"v":2,"ts":1}"#),
            snap(1, 50, LATER),
            bad("not json"),
        ],
    );
    // The replaced file no longer counts, so the ice falls back with it.
    assert_eq!(said, [false, false, true, true]);
}

#[test]
fn the_newest_snapshot_in_any_slot_decides() {
    let mut o = from_zero();
    let other = Step::Snapshot {
        slot: 1,
        text: format!(
            r#"{{"v":1,"ts":9,"session":"5e55a0a1-7c3b-4d2e-9f00-000000000001","five_hour":{{"pct":10,"resets_at":{LATER}}}}}"#
        ),
    };
    let said = moves(&mut o, &[other, snap(5, 90, LATER)]);
    assert_eq!(said, [true, false]);
}

#[test]
fn a_window_that_resets_thaws_the_sea_at_the_reset() {
    let mut o = fresh();
    let soon = o.now / 1_000 + 30;
    let said = moves(
        &mut o,
        &[snap(1, 80, soon), Step::Wait(20_000), Step::Wait(20_000)],
    );
    assert_eq!(said, [true, false, true]);
}

#[test]
fn a_session_held_by_the_plan_limit_freezes_the_sea() {
    let mut o = fresh();
    let said = moves(
        &mut o,
        &[
            Step::Start { slot: 0, name: 0 },
            Step::Wait(40_000),
            Step::Transcript {
                slot: 0,
                line: Line::Limit,
            },
            Step::Wait(10_000),
        ],
    );
    assert!(said.iter().any(|m| *m), "{said:?}");
}

#[test]
fn another_sea_ice_choice_moves_the_ice_that_is_shown() {
    let mut o = fresh();
    let said = moves(
        &mut o,
        &[
            snap(1, 80, LATER),
            Step::Press(Key::Char('s')),
            Step::Press(Key::Char(' ')),
        ],
    );
    // Auto and the five-hour choice show the same window; the seven-day choice shows none.
    assert_eq!(said, [true, false, false]);
    let said = moves(&mut o, &[Step::Press(Key::Char(' '))]);
    assert_eq!(said, [true]);
}

#[test]
fn the_ice_forms_only_past_the_start_and_a_new_start_moves_it() {
    let mut o = fresh();
    let said = moves(
        &mut o,
        &[snap(1, 60, LATER), snap(2, 75, LATER), snap(3, 76, LATER)],
    );
    assert_eq!(said, [false, false, true]);
    let said = moves(
        &mut o,
        &[
            Step::Press(Key::Char('s')),
            Step::Press(Key::Char('j')),
            Step::Press(Key::Char('l')),
            Step::Press(Key::Char('l')),
            Step::Press(Key::Char('h')),
            Step::Press(Key::Char('h')),
        ],
    );
    // Starts of 80 and 85 both leave 76% short of the ice; a start of 75 does not.
    assert_eq!(said, [false, false, true, false, false, true]);
}

#[test]
fn with_the_settings_beyond_the_oracle_a_move_of_any_choice_counts() {
    let mut o = fresh();
    play(
        &mut o,
        &[
            Step::Bytes {
                bytes: b"x".to_vec(),
                cut: 0,
            },
            Step::Press(Key::Char('s')),
        ],
    );
    o.ice_moved();
    let said = moves(&mut o, &[snap(1, 80, LATER)]);
    assert_eq!(said, [true]);
}
