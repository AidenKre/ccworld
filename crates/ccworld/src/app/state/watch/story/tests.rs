//! What happened, worked out from entries written by hand: which waits count and for how
//! long, what makes a row, its latest event and the order of the rows. It must not know the
//! file's lines.

use super::*;
use crate::logbook::Entry;

const H: u64 = 3_600_000;
const M: u64 = 60_000;
/// The time the story ends at.
const NOW: u64 = 500_000 * H;
const A: &str = "a";
const B: &str = "b";

/// `hours` and `minutes` before now.
fn ago(hours: u64, minutes: u64) -> u64 {
    NOW - hours * H - minutes * M
}

fn entry(at_ms: u64, kind: Kind, id: &str) -> Entry {
    Entry {
        at_ms,
        kind,
        id: (!id.is_empty()).then(|| id.to_owned()),
    }
}

/// The story of the last `span_h` hours of `entries`, with ccworld closed in `closed` and a
/// logbook that started long ago.
fn story_over(span_h: u64, entries: &[Entry], closed: &[(u64, u64)]) -> Story {
    let reading = Reading {
        entries: entries.to_vec(),
        closed: closed.to_vec(),
        resets: Vec::new(),
    };
    happened(&reading, span_h, NOW).unwrap()
}

fn story(entries: &[Entry]) -> Story {
    story_over(12, entries, &[])
}

/// Each row as its id, its wait and its latest event.
fn rows(story: &Story) -> Vec<(&str, u64, What, u64)> {
    story
        .rows
        .iter()
        .map(|r| (r.id.as_str(), r.waited_ms, r.latest, r.at_ms))
        .collect()
}

#[test]
fn a_session_that_only_worked_or_rested_or_left_has_no_row() {
    let told = story(&[
        entry(ago(5, 0), Kind::Arrived, A),
        entry(ago(4, 0), Kind::Working, A),
        entry(ago(3, 0), Kind::Idle, A),
        entry(ago(2, 0), Kind::Left, A),
        entry(ago(1, 0), Kind::Opened, ""),
    ]);
    assert!(told.rows.is_empty(), "{:?}", told.rows);
    assert_eq!(told.totals, Totals::default());
}

#[test]
fn two_waits_of_one_session_are_added_and_two_sessions_at_once_each_count() {
    let told = story(&[
        entry(ago(6, 0), Kind::Blocked, A),
        entry(ago(5, 0), Kind::Working, A),
        entry(ago(3, 0), Kind::Blocked, A),
        entry(ago(3, 0), Kind::Blocked, B),
        entry(ago(2, 30), Kind::Working, A),
        entry(ago(2, 0), Kind::Working, B),
    ]);
    assert_eq!(
        rows(&told),
        [
            (A, H + 30 * M, What::Waited, ago(2, 30)),
            (B, H, What::Waited, ago(2, 0)),
        ]
    );
    assert_eq!(told.totals.waited, 2);
    assert_eq!(told.totals.waited_ms, 2 * H + 30 * M);
}

#[test]
fn a_wait_ended_by_the_session_leaving_stops_there_and_says_left() {
    let told = story(&[
        entry(ago(2, 0), Kind::Blocked, A),
        entry(ago(1, 20), Kind::Left, A),
    ]);
    assert_eq!(rows(&told), [(A, 40 * M, What::Left, ago(1, 20))]);
}

#[test]
fn a_wait_over_the_spans_start_one_still_open_and_one_over_a_gap_count_the_time_seen() {
    let over_start = story_over(
        1,
        &[
            entry(ago(3, 0), Kind::Blocked, A),
            entry(ago(0, 40), Kind::Working, A),
        ],
        &[],
    );
    assert_eq!(rows(&over_start)[0].1, 20 * M);

    let open = story_over(1, &[entry(ago(3, 0), Kind::Blocked, A)], &[]);
    // It is told from its real start, and counted from the span's.
    assert_eq!(rows(&open), [(A, H, What::Waiting, ago(3, 0))]);

    let gap = [(ago(2, 0), ago(1, 0))];
    let over_gap = story_over(12, &[entry(ago(3, 0), Kind::Blocked, A)], &gap);
    assert_eq!(rows(&over_gap)[0].1, 2 * H);
    assert_eq!(over_gap.gaps, gap);

    // A gap that runs into the span is cut to it, and takes only its part of the wait.
    let cut = story_over(
        1,
        &[entry(ago(3, 0), Kind::Blocked, A)],
        &[(ago(2, 0), ago(0, 30))],
    );
    assert_eq!(rows(&cut)[0].1, 30 * M);
    assert_eq!(cut.gaps, [(ago(1, 0), ago(0, 30))]);
}

#[test]
fn a_wait_that_ended_before_the_span_is_nothing_and_an_old_failure_is_not_a_new_one() {
    let told = story_over(
        1,
        &[
            entry(ago(3, 0), Kind::Blocked, A),
            entry(ago(2, 0), Kind::Failed, A),
            entry(ago(2, 0), Kind::Finished, B),
        ],
        &[],
    );
    assert!(told.rows.is_empty(), "{:?}", told.rows);
}

#[test]
fn a_finished_turn_that_was_looked_at_stays_finished_and_the_latest_event_wins() {
    let told = story(&[
        entry(ago(4, 0), Kind::Finished, A),
        entry(ago(3, 0), Kind::Idle, A),
        entry(ago(5, 0), Kind::Finished, B),
        entry(ago(1, 0), Kind::Left, B),
    ]);
    assert_eq!(
        rows(&told),
        [
            (B, 0, What::Left, ago(1, 0)),
            (A, 0, What::Finished, ago(4, 0)),
        ]
    );
    assert_eq!(told.totals.finished, 2);
}

#[test]
fn failures_and_limits_are_counted_once_a_session() {
    let told = story(&[
        entry(ago(4, 0), Kind::Failed, A),
        entry(ago(3, 0), Kind::Working, A),
        entry(ago(2, 0), Kind::Failed, A),
        entry(ago(1, 0), Kind::Limited, B),
    ]);
    assert_eq!(
        rows(&told),
        [
            (B, 0, What::Limited, ago(1, 0)),
            (A, 0, What::Failed, ago(2, 0)),
        ]
    );
    assert_eq!((told.totals.failed, told.totals.limited), (1, 1));
}

#[test]
fn the_longest_wait_comes_first_and_a_finish_at_the_same_time_beats_the_waits_end() {
    let told = story(&[
        entry(ago(9, 0), Kind::Finished, A),
        entry(ago(3, 0), Kind::Blocked, B),
        entry(ago(2, 0), Kind::Finished, B),
    ]);
    assert_eq!(
        rows(&told),
        [
            (B, H, What::Finished, ago(2, 0)),
            (A, 0, What::Finished, ago(9, 0)),
        ]
    );
}

/// The order of the lines is the order of the states, even when a state began before the line
/// written ahead of it; and a session that arrives again is at rest.
#[test]
fn states_follow_in_the_order_written_and_an_arrival_ends_an_old_wait() {
    let told = story(&[
        entry(ago(2, 0), Kind::Working, A),
        entry(ago(2, 1), Kind::Blocked, A),
        entry(ago(3, 0), Kind::Blocked, B),
        entry(ago(1, 0), Kind::Arrived, B),
    ]);
    assert_eq!(
        rows(&told),
        [
            (A, 2 * H + M, What::Waiting, ago(2, 1)),
            (B, 2 * H, What::Waited, ago(1, 0)),
        ]
    );
}

#[test]
fn a_plan_limit_in_the_span_is_kept_with_its_reset_when_known() {
    let reading = Reading {
        entries: vec![
            entry(ago(20, 0), Kind::PlanLimit, ""),
            entry(ago(5, 0), Kind::PlanLimit, ""),
            entry(ago(2, 0), Kind::PlanLimit, ""),
        ],
        closed: Vec::new(),
        resets: vec![(ago(5, 0), 77)],
    };
    let told = happened(&reading, 12, NOW).unwrap();
    assert_eq!(
        told.limits,
        [
            LimitHit {
                at_ms: ago(5, 0),
                resets_at_s: Some(77)
            },
            LimitHit {
                at_ms: ago(2, 0),
                resets_at_s: None
            },
        ]
    );
}

#[test]
fn no_line_is_no_logbook_and_a_logbook_younger_than_the_span_says_from_when() {
    let none = Reading {
        closed: vec![(0, NOW)],
        ..Reading::default()
    };
    assert_eq!(happened(&none, 12, NOW), None);
    // Only signs that ccworld was open: a logbook, with nothing in it.
    let quiet = story_over(12, &[], &[(0, ago(2, 0))]);
    assert_eq!(quiet.known_from_ms, Some(ago(2, 0)));
    assert_eq!(quiet.gaps, []);
    assert_eq!((quiet.span_h, quiet.now_ms), (12, NOW));
    // A logbook older than the span says nothing of its start.
    assert_eq!(story_over(1, &[], &[(0, ago(2, 0))]).known_from_ms, None);
    // Before the first line nothing was seen, so nothing of it counts.
    let early = story_over(12, &[entry(ago(6, 0), Kind::Blocked, A)], &[(0, ago(2, 0))]);
    assert_eq!(rows(&early)[0].1, 2 * H);
}

#[test]
fn a_session_resumed_after_leaving_says_again_what_it_said_before() {
    let finished = entry(ago(5, 0), Kind::Finished, A);
    let left = |h| entry(ago(h, 0), Kind::Left, A);
    let arrived = |h| entry(ago(h, 0), Kind::Arrived, A);
    let back = [(A, 0, What::Finished, ago(5, 0))];
    let told = story(&[finished.clone(), left(4), arrived(3)]);
    assert_eq!(rows(&told), back);
    let told = story(&[finished.clone(), left(4), arrived(3), left(2), arrived(1)]);
    assert_eq!(rows(&told), back);
    let told = story(&[finished.clone(), left(4), left(3), arrived(2)]);
    assert_eq!(rows(&told), back);
    let told = story(&[finished, left(4), arrived(3), left(2)]);
    assert_eq!(rows(&told), [(A, 0, What::Left, ago(2, 0))]);
    // Nothing before it left: there is nothing to bring back, and no row.
    let told = story(&[left(4), arrived(3)]);
    assert!(told.rows.is_empty(), "{:?}", told.rows);
}

#[test]
fn a_session_cut_off_after_the_limit_is_told_as_that_and_counted_once() {
    let told = story(&[
        entry(ago(6, 0), Kind::Limited, A),
        entry(ago(1, 0), Kind::Idle, A),
        entry(ago(1, 0), Kind::CutOff, A),
    ]);
    assert_eq!(rows(&told), [(A, 0, What::CutOff, ago(1, 0))]);
    assert_eq!(told.totals.limited, 1);
}
