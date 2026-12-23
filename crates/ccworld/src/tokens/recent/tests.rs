//! Tests for the hourly output of the last hours: every session counted, the keeper's and ended
//! ones too, folded days and older hours left out, a gap left at nothing, and the hours moving
//! on when the clock passes into the next one.

use super::*;
use crate::tokens::{Counts, SessionHistory, Tally};

/// Noon of some day, in seconds.
const NOON: u64 = 1_700_000_000 / 86_400 * 86_400 + 12 * 3600;

fn output(n: u64) -> Tally {
    Tally {
        counts: Counts {
            input: 7,
            output: n,
            ..Counts::default()
        },
        ..Tally::default()
    }
}

fn history(sessions: &[(&str, &[(u64, u64)])]) -> History {
    let mut history = History::default();
    for &(id, hours) in sessions {
        let mut session = SessionHistory::default();
        for &(hour, n) in hours {
            session.hours.insert(hour, output(n));
        }
        history.sessions.insert(id.to_owned(), session);
    }
    history
}

#[test]
fn sessions_are_summed_by_hour_with_the_current_one_last() {
    let mut history = history(&[
        (
            "a",
            &[
                (NOON - 16 * 3600, 1000),
                (NOON - 15 * 3600, 3),
                (NOON - 3600, 40),
                (NOON, 500),
                (NOON + 3600, 9),
            ],
        ),
        ("b", &[(NOON - 3600, 2)]),
    ]);
    if let Some(keeper) = history.sessions.get_mut("b") {
        keeper.label.keeper = true;
    }
    // A folded day is not an hour.
    if let Some(old) = history.sessions.get_mut("a") {
        old.days
            .insert(i64::try_from(NOON / 86_400).unwrap(), output(70_000));
    }
    let got = history.recent_output((NOON + 3599) * 1000 + 999);
    let mut want = [0; RECENT_HOURS];
    want[0] = 3;
    want[14] = 42;
    want[15] = 500;
    assert_eq!(got, want);

    // The next hour: every figure moves one place older and the oldest leaves.
    let got = history.recent_output((NOON + 3600) * 1000);
    let mut want = [0; RECENT_HOURS];
    want[13] = 42;
    want[14] = 500;
    want[15] = 9;
    assert_eq!(got, want);
}

#[test]
fn an_empty_history_and_a_clock_before_the_sixteenth_hour_hold_nothing_wrong() {
    assert_eq!(History::default().recent_output(0), [0; RECENT_HOURS]);
    let history = history(&[("a", &[(0, 5), (3600, 6)])]);
    let got = history.recent_output(3600 * 1000);
    assert_eq!((got[14], got[15], got.iter().sum::<u64>()), (5, 6, 11));
}
