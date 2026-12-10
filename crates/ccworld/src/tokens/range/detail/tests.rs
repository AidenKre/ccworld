//! Tests that the detail is summed over exactly the buckets the table's rows are: every step
//! and hour windows of both kinds, on a history made by hand where each bucket's request count
//! equals its output.

use super::*;
use crate::tokens::range::{query, query_hours};
use crate::tokens::{Counts, Tally};
use std::collections::BTreeSet;

/// 2026-01-20T10:00:00Z, the start of an hour.
const H: u64 = 1_768_903_200;
const NOW: u64 = H + 1800;

fn utc(_: u64) -> i32 {
    0
}

fn tally(output: u64) -> Tally {
    Tally {
        counts: Counts {
            output,
            ..Counts::default()
        },
        ..Tally::default()
    }
}

fn detail(requests: u64) -> Detail {
    Detail {
        requests,
        ..Detail::default()
    }
}

/// Two sessions with hours from now to nine days back and days back to a year ago, each
/// bucket holding a different power of two so that any wrong bucket shows.
fn history() -> History {
    let mut h = History::default();
    let mut bit = 1;
    let today = i64::try_from(NOW / 86_400).unwrap();
    for id in ["s1", "s2"] {
        let s = h.sessions.entry(id.to_owned()).or_default();
        for back in [0, 1, 4, 5, 30, 200] {
            s.hours.insert(H - back * 3600, tally(bit));
            s.hour_detail.insert(H - back * 3600, detail(bit));
            bit *= 2;
        }
        for back in [9, 20, 100, 400] {
            s.days.insert(today - back, tally(bit));
            s.day_detail.insert(today - back, detail(bit));
            bit *= 2;
        }
    }
    h
}

fn by_row(rows: &[crate::tokens::range::Row]) -> BTreeMap<String, u64> {
    rows.iter()
        .map(|r| (r.session.clone(), r.tally.counts.output))
        .collect()
}

fn by_detail(d: &BTreeMap<String, Detail>) -> BTreeMap<String, u64> {
    d.iter().map(|(id, d)| (id.clone(), d.requests)).collect()
}

#[test]
fn every_step_sums_the_detail_of_the_buckets_its_rows_sum() {
    let h = history();
    let live = BTreeSet::new();
    for range in Range::ALL {
        let table = query(&h, range, NOW, &live, &utc);
        let sums = details(&h, range, NOW, &utc);
        assert_eq!(by_detail(&sums), by_row(&table.rows), "{}", range.label());
    }
}

#[test]
fn an_hour_window_sums_the_detail_of_its_hours_only() {
    let h = history();
    let live = BTreeSet::new();
    for (from, until) in [
        (H - 5 * 3600, H),
        (H - 5 * 3600, H + 3600),
        (H - 4 * 3600 - 1, H - 3599),
        (H, H - 3600),
        (0, u64::MAX),
    ] {
        let table = query_hours(&h, from, until, &live, &utc);
        let sums = details_hours(&h, from, until);
        assert_eq!(by_detail(&sums), by_row(&table.rows), "{from}..{until}");
    }
    let five = details_hours(&h, H - 5 * 3600, H);
    assert_eq!(five["s1"].requests, 2 + 4 + 8);
}

#[test]
fn a_session_with_no_detail_in_the_window_is_left_out() {
    let mut h = history();
    h.sessions
        .entry("s3".to_owned())
        .or_default()
        .hours
        .insert(H, tally(1));
    let sums = details_hours(&h, H, H + 3600);
    assert!(sums.contains_key("s1") && !sums.contains_key("s3"));
}
