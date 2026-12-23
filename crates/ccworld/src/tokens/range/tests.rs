//! Tests for the range query: every step's boundaries on both sides, the day ranges across
//! time zones, shares and cold shares with nothing to divide, ordering, the total against the
//! rows, how far back the history goes, and how few times the time zone is asked.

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

fn day(h: &mut History, session: &str, day: i64, output: u64) {
    let s = h.sessions.entry(session.to_owned()).or_default();
    s.days.insert(day, tally(output));
}

fn utc(_: u64) -> i32 {
    0
}

fn none() -> BTreeSet<String> {
    BTreeSet::new()
}

fn output(table: &Table) -> u64 {
    table.total.tally.counts.output
}

fn range(label: &str) -> Range {
    *Range::ALL.iter().find(|r| r.label() == label).unwrap()
}

#[test]
fn there_are_thirty_steps_in_order_and_five_hours_is_the_default() {
    let labels: Vec<&str> = Range::ALL.iter().map(|r| r.label()).collect();
    assert_eq!(
        labels,
        [
            "1h", "2h", "3h", "4h", "5h", "6h", "7h", "8h", "9h", "10h", "11h", "12h", "15h",
            "18h", "21h", "24h", "2d", "3d", "4d", "5d", "6d", "7d", "2w", "3w", "4w", "2mo",
            "3mo", "6mo", "12mo", "all"
        ]
    );
    assert_eq!(Range::DEFAULT.label(), "5h");
}

#[test]
fn the_steps_walk_one_at_a_time_and_stop_at_the_ends() {
    for pair in Range::ALL.windows(2) {
        assert_eq!(pair[0].next(), pair[1]);
        assert_eq!(pair[1].prev(), pair[0]);
    }
    assert_eq!(range("all").next(), range("all"));
    assert_eq!(range("1h").prev(), range("1h"));
}

#[test]
fn only_the_ranges_up_to_seven_days_are_hourly() {
    for r in Range::ALL {
        let expected = !["2w", "3w", "4w", "2mo", "3mo", "6mo", "12mo", "all"].contains(&r.label());
        assert_eq!(r.hourly(), expected, "{}", r.label());
    }
}

/// The hours each hourly step takes before the current one.
const HOURS_BACK: [(&str, u64); 22] = [
    ("1h", 1),
    ("2h", 2),
    ("3h", 3),
    ("4h", 4),
    ("5h", 5),
    ("6h", 6),
    ("7h", 7),
    ("8h", 8),
    ("9h", 9),
    ("10h", 10),
    ("11h", 11),
    ("12h", 12),
    ("15h", 15),
    ("18h", 18),
    ("21h", 21),
    ("24h", 24),
    ("2d", 48),
    ("3d", 72),
    ("4d", 96),
    ("5d", 120),
    ("6d", 144),
    ("7d", 168),
];

#[test]
fn an_hourly_range_takes_the_current_hour_and_its_whole_hours_before_it() {
    for (label, back) in HOURS_BACK {
        let mut h = History::default();
        hour(&mut h, "a", H - back * 3600 - 3600, 1000);
        hour(&mut h, "a", H - back * 3600, 1);
        hour(&mut h, "a", H, 20);
        let table = query(&h, range(label), NOW, &none(), &utc);
        assert_eq!(output(&table), 21, "{label}");
        // One hour later the oldest of them has gone.
        let later = query(&h, range(label), NOW + 3600, &none(), &utc);
        assert_eq!(output(&later), 20, "{label}");
    }
}

#[test]
fn a_range_that_reaches_before_the_epoch_starts_at_zero() {
    let mut h = History::default();
    hour(&mut h, "a", 0, 7);
    let table = query(&h, range("all"), NOW, &none(), &utc);
    assert_eq!(output(&table), 7);
    let table = query(&h, range("1h"), 3599, &none(), &utc);
    assert_eq!(output(&table), 7);
    let table = query(&h, range("1h"), 7200, &none(), &utc);
    assert_eq!(output(&table), 0);
}

/// Day ranges beyond a week, and how many local days up to today they take.
const DAYS: [(&str, i64); 7] = [
    ("2w", 14),
    ("3w", 21),
    ("4w", 28),
    ("2mo", 60),
    ("3mo", 90),
    ("6mo", 180),
    ("12mo", 365),
];

#[test]
fn a_day_range_takes_whole_local_days_and_the_hours_since_in_any_zone() {
    for off in [0_i32, 3600, -5 * 3600, 5 * 3600 + 1800] {
        let at = move |_: u64| off;
        let today = local_day(NOW, &at);
        for (label, days) in DAYS {
            let first = today - (days - 1);
            let midnight = u64::try_from(first * 86_400 - i64::from(off)).unwrap();
            let mut h = History::default();
            day(&mut h, "a", first - 1, 1000);
            day(&mut h, "a", first, 1);
            hour(&mut h, "a", midnight - 3600, 1000);
            hour(&mut h, "a", midnight, 20);
            hour(&mut h, "a", H, 300);
            let table = query(&h, range(label), NOW, &none(), &at);
            assert_eq!(output(&table), 321, "{label} at {off}");
        }
    }
}

#[test]
fn the_longer_ranges_add_day_totals_and_hour_totals_that_have_not_folded_yet() {
    let mut h = History::default();
    let today = local_day(NOW, &utc);
    hour(&mut h, "a", H - 3600, 5);
    day(&mut h, "a", today - 20, 7);
    day(&mut h, "b", today - 40, 11);
    assert_eq!(output(&query(&h, range("2w"), NOW, &none(), &utc)), 5);
    assert_eq!(output(&query(&h, range("3w"), NOW, &none(), &utc)), 12);
    assert_eq!(output(&query(&h, range("2mo"), NOW, &none(), &utc)), 23);
    assert_eq!(output(&query(&h, range("7d"), NOW, &none(), &utc)), 5);
}

#[test]
fn a_folded_history_gives_the_same_totals_as_an_unfolded_one() {
    for off in [0_i32, 3600, -5 * 3600] {
        let at = move |_: u64| off;
        let mut h = History::default();
        for back in 0..400_u64 {
            hour(&mut h, "a", H - back * 3600, back + 1);
        }
        let mut folded = h.clone();
        assert!(folded.fold(NOW, &at));
        assert!(folded.sessions["a"].hours.len() < h.sessions["a"].hours.len());
        for label in ["2w", "3w", "4w", "all"] {
            let (r, f) = (
                query(&h, range(label), NOW, &none(), &at),
                query(&folded, range(label), NOW, &none(), &at),
            );
            assert_eq!(r.total.tally, f.total.tally, "{label} at {off}");
        }
    }
}

#[test]
fn all_takes_everything_and_is_never_short() {
    let mut h = History::default();
    hour(&mut h, "a", H, 3);
    day(&mut h, "a", 5, 4);
    let table = query(&h, range("all"), NOW, &none(), &utc);
    assert_eq!(output(&table), 7);
    assert!(!table.short);
    assert_eq!(table.covers_from_s, Some(5 * 86_400));
}

#[test]
fn an_empty_history_has_no_rows_no_shares_and_no_reach() {
    for r in Range::ALL {
        let table = query(&History::default(), r, NOW, &none(), &utc);
        assert!(table.rows.is_empty(), "{}", r.label());
        assert_eq!(table.total.tally, Tally::default());
        assert_eq!(table.total.share_permille, None);
        assert_eq!(table.total.cold_permille, None);
        assert_eq!((table.covers_from_s, table.short), (None, false));
    }
}

#[test]
fn a_range_longer_than_the_history_says_where_the_history_begins() {
    let mut h = History::default();
    hour(&mut h, "a", H - 3 * 3600, 3);
    let five = query(&h, range("5h"), NOW, &none(), &utc);
    assert_eq!((five.short, five.covers_from_s), (true, Some(H - 3 * 3600)));
    // The range begins at the very hour the history does: not short.
    let three = query(&h, range("3h"), NOW, &none(), &utc);
    assert!(!three.short);
    let two = query(&h, range("2h"), NOW, &none(), &utc);
    assert!(!two.short);
    assert_eq!(output(&two), 0);
    let week = query(&h, range("2w"), NOW, &none(), &utc);
    assert!(week.short);
}

#[test]
fn a_session_with_nothing_in_the_range_is_left_out_and_ended_ones_and_the_keeper_stay() {
    let mut h = History::default();
    hour(&mut h, "old", H - 100 * 3600, 9);
    hour(&mut h, "ended", H, 4);
    hour(&mut h, "keeper", H, 8);
    hour(&mut h, "alive", H, 6);
    hour(&mut h, "zero", H, 0);
    let mark = Label {
        keeper: true,
        ..Label::default()
    };
    h.label("keeper", &mark);
    let live = BTreeSet::from(["alive".to_owned()]);
    let table = query(&h, range("5h"), NOW, &live, &utc);
    let shape: Vec<(&str, bool, bool)> = table
        .rows
        .iter()
        .map(|r| (r.session.as_str(), r.live, r.label.keeper))
        .collect();
    assert_eq!(
        shape,
        [
            ("keeper", false, true),
            ("alive", true, false),
            ("ended", false, false)
        ]
    );
}

#[test]
fn rows_are_most_output_first_then_by_session_id() {
    let mut h = History::default();
    for (id, out) in [("c", 5), ("a", 5), ("b", 9), ("d", 1)] {
        hour(&mut h, id, H, out);
    }
    let table = query(&h, range("1h"), NOW, &none(), &utc);
    let ids: Vec<&str> = table.rows.iter().map(|r| r.session.as_str()).collect();
    assert_eq!(ids, ["b", "a", "c", "d"]);
}

#[test]
fn shares_are_thousandths_of_all_output_and_empty_when_there_is_none() {
    let mut h = History::default();
    hour(&mut h, "a", H, 1);
    hour(&mut h, "b", H, 2);
    hour(&mut h, "c", H, 1);
    let table = query(&h, range("1h"), NOW, &none(), &utc);
    let shares: Vec<_> = table.rows.iter().map(|r| r.share_permille).collect();
    assert_eq!(shares, [Some(500), Some(250), Some(250)]);
    assert_eq!(table.total.share_permille, Some(1000));
    // A session that only read has no output, so no share, and neither has the total.
    let mut quiet = History::default();
    quiet.sessions.entry("r".into()).or_default().hours.insert(
        H,
        Tally {
            counts: Counts {
                input: 5,
                ..Counts::default()
            },
            ..Tally::default()
        },
    );
    let table = query(&quiet, range("1h"), NOW, &none(), &utc);
    assert_eq!(table.rows[0].share_permille, None);
    assert_eq!(table.total.share_permille, None);
}

#[test]
fn rounding_goes_to_the_nearest_thousandth_and_cannot_overflow() {
    assert_eq!(permille(1, 3), Some(333));
    assert_eq!(permille(2, 3), Some(667));
    assert_eq!(permille(1, 2000), Some(1));
    assert_eq!(permille(1, 4000), Some(0));
    assert_eq!(permille(0, 5), Some(0));
    assert_eq!(permille(5, 0), None);
    assert_eq!(permille(u64::MAX, u64::MAX), Some(1000));
    assert_eq!(permille(u64::MAX / 2, u64::MAX), Some(500));
    assert_eq!(permille(u64::MAX, 1), Some(u16::MAX));
}

#[test]
fn the_cold_share_is_cold_requests_over_counted_ones_and_empty_with_none_counted() {
    let mut h = History::default();
    let s = h.sessions.entry("a".into()).or_default();
    s.hours.insert(
        H,
        Tally {
            cold: 1,
            counted: 4,
            ..tally(1)
        },
    );
    s.hours.insert(
        H - 3600,
        Tally {
            cold: 1,
            counted: 0,
            ..tally(1)
        },
    );
    h.sessions
        .entry("b".into())
        .or_default()
        .hours
        .insert(H, tally(1));
    let table = query(&h, range("2h"), NOW, &none(), &utc);
    let by = |id: &str| {
        table
            .rows
            .iter()
            .find(|r| r.session == id)
            .unwrap()
            .cold_permille
    };
    assert_eq!(by("a"), Some(500));
    assert_eq!(by("b"), None);
    assert_eq!(table.total.cold_permille, Some(500));
}

#[test]
fn the_total_row_is_the_sum_of_the_rows_for_every_range() {
    let mut h = History::default();
    let today = local_day(NOW, &utc);
    for (n, id) in ["a", "b", "c"].into_iter().enumerate() {
        let n = n as u64 + 1;
        for back in [0_u64, 5, 30, 100, 300] {
            hour(&mut h, id, H - back * 3600, n * (back + 1));
        }
        for back in [20, 50, 200] {
            day(&mut h, id, today - back, n * 1000);
        }
        let s = h.sessions.get_mut(id).unwrap();
        for t in s.hours.values_mut().chain(s.days.values_mut()) {
            t.counted = 3 * n;
            t.cold = n;
            t.subagent_output = n;
            t.counts.input = n + 7;
            t.counts.cache_read = n + 8;
            t.counts.cache_write = n + 9;
        }
    }
    for r in Range::ALL {
        let table = query(&h, r, NOW, &none(), &utc);
        let mut sum = Tally::default();
        table.rows.iter().for_each(|row| sum.add(&row.tally));
        assert_eq!(table.total.tally, sum, "{}", r.label());
        assert!(table.total.session.is_empty() && !table.total.live);
    }
    let all = query(&h, range("all"), NOW, &none(), &utc);
    assert_eq!(all.rows.len(), 3);
    assert_eq!(all.total.tally.subagent_output, 8 * (1 + 2 + 3));
}

#[test]
fn the_time_zone_is_asked_a_few_times_however_many_buckets_there_are() {
    let mut h = History::default();
    for back in 0..2000_u64 {
        hour(&mut h, "a", H - back * 3600, 1);
    }
    for back in 0..2000_i64 {
        day(&mut h, "b", 10_000 + back, 1);
    }
    for label in ["5h", "7d", "4w", "12mo", "all"] {
        let asked = Cell::new(0);
        let at = |_: u64| {
            asked.set(asked.get() + 1);
            0
        };
        let table = query(&h, range(label), NOW, &none(), &at);
        // A day's start is asked about at both ends of the offsets there are, and again where they differ.
        assert!(asked.get() <= 8, "{label}: {}", asked.get());
        assert!(output(&table) > 0);
    }
}

#[test]
fn the_time_zone_is_not_asked_once_for_each_session_with_old_days() {
    let mut h = History::default();
    // Thirty sessions, each whose first day is a different one: a lookup for each would be
    // thirty spawned `date`s on the thread that draws.
    for n in 0..30_i64 {
        day(&mut h, &format!("s{n:02}"), 20_000 + n, 1);
        hour(&mut h, &format!("s{n:02}"), H, 1);
    }
    for label in ["5h", "24h", "7d", "4w", "all"] {
        let asked = Cell::new(0);
        let at = |_: u64| {
            asked.set(asked.get() + 1);
            0
        };
        let table = query(&h, range(label), NOW, &none(), &at);
        assert!(asked.get() <= 8, "{label}: {}", asked.get());
        assert_eq!(table.covers_from_s, Some(20_000 * 86_400), "{label}");
    }
}

#[test]
fn every_step_is_found_by_its_label_and_nothing_else_is() {
    for step in Range::ALL {
        assert_eq!(Range::named(step.label()), Some(step));
    }
    for other in ["", "5H", "0h", "1w", "5h ", "al"] {
        assert_eq!(Range::named(other), None, "{other:?}");
    }
}

#[test]
fn a_range_starts_where_its_sum_does_and_all_has_no_start() {
    assert_eq!(range("1h").starts_at(NOW, &utc), Some(H - 3600));
    assert_eq!(range("7d").starts_at(NOW, &utc), Some(H - 168 * 3600));
    let east = |_: u64| 3600;
    let first = local_day(NOW, &east) - 13;
    let midnight = u64::try_from(first * 86_400 - 3600).unwrap();
    assert_eq!(range("2w").starts_at(NOW, &east), Some(midnight));
    assert_eq!(range("all").starts_at(NOW, &utc), None);
}

#[test]
fn an_hours_window_sums_the_hours_starting_inside_it_and_no_day_totals() {
    let mut h = History::default();
    hour(&mut h, "a", H - 3 * 3600, 1000);
    hour(&mut h, "a", H - 2 * 3600, 20);
    hour(&mut h, "b", H - 3600, 3);
    hour(&mut h, "a", H, 400);
    day(&mut h, "a", local_day(NOW, &utc), 50_000);
    let table = query_hours(&h, H - 2 * 3600, H, &none(), &utc);
    assert_eq!(output(&table), 23);
    let ids: Vec<&str> = table.rows.iter().map(|r| r.session.as_str()).collect();
    assert_eq!(ids, ["a", "b"]);
    // Only an hour that starts inside the bounds counts.
    assert_eq!(
        output(&query_hours(&h, H - 3599, H + 1, &none(), &utc)),
        400
    );
    assert_eq!(
        output(&query_hours(&h, H - 3600, H + 1, &none(), &utc)),
        403
    );
    assert_eq!(output(&query_hours(&h, H, H, &none(), &utc)), 0);
    assert_eq!(output(&query_hours(&h, H, H - 3600, &none(), &utc)), 0);
}

#[test]
fn an_hours_window_before_the_history_is_short() {
    let mut h = History::default();
    hour(&mut h, "a", H - 3600, 7);
    let at_start = query_hours(&h, H - 3600, H + 3600, &none(), &utc);
    assert_eq!(
        (at_start.short, at_start.covers_from_s),
        (false, Some(H - 3600))
    );
    let before = query_hours(&h, H - 7200, H + 3600, &none(), &utc);
    assert!(before.short);
    assert_eq!(output(&before), 7);
}
