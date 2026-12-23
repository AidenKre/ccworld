//! Tests for the breakdown: hours and days, newest first, empty periods left out, shares of
//! the session's range, days across zones, a clock change inside the range, and that the
//! periods add up to the session's row of the table.

use std::cell::Cell;

use super::*;
use crate::tokens::Counts;

/// 2026-01-20T10:00:00Z, the start of an hour; every `now` below is half past it.
const H: u64 = 1_768_903_200;
const NOW: u64 = H + 1800;

fn tally(output: u64) -> Tally {
    Tally {
        counts: Counts {
            output,
            ..Counts::default()
        },
        ..Tally::default()
    }
}

fn hour(h: &mut History, session: &str, start_s: u64, output: u64) {
    let s = h.sessions.entry(session.to_owned()).or_default();
    s.hours.insert(start_s, tally(output));
}

fn utc(_: u64) -> i32 {
    0
}

fn range(label: &str) -> Range {
    *Range::ALL.iter().find(|r| r.label() == label).unwrap()
}

fn cold_hour(h: &mut History, session: &str, start_s: u64, output: u64, cold: u64, counted: u64) {
    let t = Tally {
        cold,
        counted,
        ..tally(output)
    };
    h.sessions
        .entry(session.to_owned())
        .or_default()
        .hours
        .insert(start_s, t);
}

fn outputs(periods: &[Period]) -> Vec<u64> {
    periods.iter().map(|p| p.tally.counts.output).collect()
}

#[test]
fn hours_come_newest_first_with_the_empty_ones_left_out() {
    let mut h = History::default();
    hour(&mut h, "a", H - 5 * 3600, 100);
    hour(&mut h, "a", H - 3600, 0);
    cold_hour(&mut h, "a", H, 300, 1, 4);
    hour(&mut h, "a", H - 6 * 3600, 999);
    hour(&mut h, "b", H, 50);
    let got = breakdown(&h, "a", range("5h"), NOW, &utc);
    assert_eq!(outputs(&got), [300, 100]);
    let whens: Vec<When> = got.iter().map(|p| p.when).collect();
    let hour_at = |start_s| When::Hour {
        start_s,
        offset_s: 0,
    };
    assert_eq!(whens, [hour_at(H), hour_at(H - 5 * 3600)]);
    assert_eq!(got[0].share_permille, Some(750));
    assert_eq!(got[1].share_permille, Some(250));
    assert_eq!(got[0].cold_permille, Some(250));
    assert_eq!(got[1].cold_permille, None);
}

#[test]
fn a_session_with_nothing_in_the_range_or_not_there_has_no_periods() {
    let mut h = History::default();
    hour(&mut h, "a", H - 10 * 3600, 100);
    assert_eq!(breakdown(&h, "a", range("5h"), NOW, &utc), Vec::new());
    assert_eq!(breakdown(&h, "zz", range("5h"), NOW, &utc), Vec::new());
    assert_eq!(breakdown(&h, "a", range("1h"), NOW, &utc), Vec::new());
}

#[test]
fn a_range_over_seven_days_is_by_local_day_with_recent_hours_folded_in() {
    // Ten hours ahead of UTC: 13:00Z is 23:00 and 14:00Z is 00:00 of the next local day.
    let zone = |_: u64| 36_000;
    let mut h = History::default();
    let noon = H + 3 * 3600;
    hour(&mut h, "a", noon, 10);
    hour(&mut h, "a", noon + 3600, 20);
    let day_of_noon = local_day_by(noon, 36_000);
    let s = h.sessions.get_mut("a").unwrap();
    s.days.insert(day_of_noon - 12, tally(500));
    s.days.insert(day_of_noon - 11, tally(0));
    s.days.insert(day_of_noon - 40, tally(900));
    let got = breakdown(&h, "a", range("4w"), NOW + 4 * 3600, &zone);
    let whens: Vec<When> = got.iter().map(|p| p.when).collect();
    assert_eq!(
        whens,
        [
            When::Day(day_of_noon + 1),
            When::Day(day_of_noon),
            When::Day(day_of_noon - 12)
        ]
    );
    assert_eq!(outputs(&got), [20, 10, 500]);
    assert_eq!(got[2].share_permille, Some(943));
    let all = breakdown(&h, "a", range("all"), NOW + 4 * 3600, &zone);
    assert_eq!(outputs(&all), [20, 10, 500, 900]);
}

#[test]
fn a_day_holds_the_hours_and_the_folded_day_that_share_its_date() {
    let mut h = History::default();
    hour(&mut h, "a", H, 7);
    hour(&mut h, "a", H - 3600, 5);
    let today = local_day_by(H, 0);
    h.sessions
        .get_mut("a")
        .unwrap()
        .days
        .insert(today, tally(100));
    let got = breakdown(&h, "a", range("2w"), NOW, &utc);
    assert_eq!(outputs(&got), [112]);
}

#[test]
fn the_zone_is_asked_twice_unless_a_clock_change_falls_inside_the_range() {
    let mut h = History::default();
    for back in 0..5 {
        hour(&mut h, "a", H - back * 3600, 1);
    }
    let asked = Cell::new(0u32);
    let steady = |_: u64| {
        asked.set(asked.get() + 1);
        3600
    };
    let got = breakdown(&h, "a", range("5h"), NOW, &steady);
    assert_eq!(got.len(), 5);
    // One for the first hour and one for now, however many hours there are.
    assert_eq!(asked.get(), 2);
    // The clocks went forward 30 minutes into the range.
    let change = |s: u64| if s < H - 2 * 3600 { 0 } else { 3600 };
    let got = breakdown(&h, "a", range("5h"), NOW, &change);
    let offsets: Vec<i32> = got
        .iter()
        .map(|p| match p.when {
            When::Hour { offset_s, .. } => offset_s,
            When::Day(_) => -1,
        })
        .collect();
    assert_eq!(offsets, [3600, 3600, 3600, 0, 0]);
}

#[test]
fn the_periods_add_up_to_the_sessions_row_of_the_table() {
    let mut h = History::default();
    cold_hour(&mut h, "a", H, 300, 1, 4);
    cold_hour(&mut h, "a", H - 3600, 100, 0, 2);
    hour(&mut h, "b", H, 9);
    for label in ["5h", "24h", "2w", "all"] {
        let r = range(label);
        let table = super::super::query(&h, r, NOW, &std::collections::BTreeSet::new(), &utc);
        let row = table.rows.iter().find(|row| row.session == "a").unwrap();
        let mut sum = Tally::default();
        for p in breakdown(&h, "a", r, NOW, &utc) {
            sum.add(&p.tally);
        }
        assert_eq!(sum, row.tally, "{label}");
    }
}

#[test]
fn a_clock_change_inside_a_week_asks_the_zone_a_few_times_not_once_per_hour() {
    let mut h = History::default();
    for back in 0..168 {
        hour(&mut h, "a", H - back * 3600, 1);
    }
    // The clocks went forward at H - 80 h.
    let change = |s: u64| if s < H - 80 * 3600 { 0 } else { 3600 };
    let asked = Cell::new(0u32);
    let counting = |s: u64| {
        asked.set(asked.get() + 1);
        change(s)
    };
    let got = breakdown(&h, "a", range("7d"), NOW, &counting);
    assert_eq!(got.len(), 168);
    assert!(asked.get() <= 10, "{} questions", asked.get());
    for (back, period) in got.iter().enumerate() {
        let want = change(H - u64::try_from(back).unwrap() * 3600);
        let When::Hour { offset_s, .. } = period.when else {
            panic!("not an hour");
        };
        assert_eq!(offset_s, want, "{back} hours back");
    }
}
