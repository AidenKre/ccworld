//! Tests for folding with an offset that is slow or may not answer: how many instants one
//! fold asks about, that the rest is folded later, that a failure folds nothing by a guess, and
//! that asking about a day's first and last hour agrees with asking about every hour.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use super::*;
use crate::claude::transcript::usage::Counts;
use crate::tokens::Reply;

/// 2026-01-02T02:00:00Z.
const H: u64 = 1_767_322_800;

fn reply(ts_s: u64) -> Reply {
    Reply {
        id: format!("m{ts_s}"),
        ts_ms: ts_s * 1000,
        counts: Counts {
            output: 1,
            ..Counts::default()
        },
        cold: Some(false),
        subagent: false,
        top_up: false,
        cwd_folder: None,
    }
}

/// A session with a reply in every hour of `days` days ending at `end_s`.
fn every_hour(days: u64, end_s: u64) -> History {
    let mut h = History::default();
    for hour in 0..days * 24 {
        h.add("s1", &reply(end_s - hour * 3600));
    }
    h
}

fn output(h: &History) -> u64 {
    h.sessions
        .values()
        .flat_map(|s| s.hours.values().chain(s.days.values()))
        .map(|t| t.counts.output)
        .sum()
}

/// A zone that moves from +11 h to +10 h at `change`.
fn sydney(change: u64) -> impl Fn(u64) -> i32 {
    move |s| if s < change { 39_600 } else { 36_000 }
}

#[test]
fn a_fold_asks_about_few_instants_and_a_later_one_folds_the_rest() {
    let now = H + HOURLY_KEEP_S + 40 * 86_400;
    let mut h = every_hour(30, now - HOURLY_KEEP_S - 3 * 86_400);
    let before = output(&h);
    // What the caller remembers between folds, as the worker does.
    let memo: RefCell<BTreeMap<u64, i32>> = RefCell::new(BTreeMap::new());
    let spawned = Cell::new(0);
    let at = |s: u64| {
        let mut memo = memo.borrow_mut();
        Some(*memo.entry(s).or_insert_with(|| {
            spawned.set(spawned.get() + 1);
            3600
        }))
    };
    let mut folds = 0;
    loop {
        let before_spawns = spawned.get();
        let folded = h.fold_within(now, &at, 16);
        assert!(spawned.get() - before_spawns <= 16, "fold {folds}");
        folds += 1;
        if !folded {
            break;
        }
        assert!(folds < 20, "never finishes");
    }
    // 30 days of 24 hours: two instants a day and one for the cutoff, not 720.
    assert!(folds > 2, "{folds}");
    assert!(spawned.get() <= 1 + 2 * 31 + 2, "{}", spawned.get());
    assert_eq!(output(&h), before);
    assert!(h.sessions["s1"].hours.is_empty());
    let mut whole = every_hour(30, now - HOURLY_KEEP_S - 3 * 86_400);
    whole.fold(now, &|_| 3600);
    assert_eq!(h, whole);
}

#[test]
fn a_day_asked_about_at_both_ends_folds_as_asking_about_every_hour_does() {
    // The zone's clocks go back at 16:00 UTC, mid-day in local time.
    let change = (H / 86_400 + 5) * 86_400 + 16 * 3600;
    let at = sydney(change);
    let now = H + HOURLY_KEEP_S + 40 * 86_400;
    let mut sampled = every_hour(12, change + 6 * 86_400);
    let mut every = sampled.clone();
    let asked = Cell::new(0);
    let counting = |s: u64| {
        asked.set(asked.get() + 1);
        Some(at(s))
    };
    assert!(sampled.fold_within(now, &counting, usize::MAX));
    // The per-hour answer: each hour in the local day of its start.
    let mut expected: BTreeMap<i64, u64> = BTreeMap::new();
    for hour in every.sessions["s1"].hours.keys() {
        *expected.entry(local_day(*hour, &at)).or_default() += 1;
    }
    every.fold(now, &at);
    assert_eq!(sampled, every);
    let got: BTreeMap<i64, u64> = sampled.sessions["s1"]
        .days
        .iter()
        .map(|(d, t)| (*d, t.counts.output))
        .collect();
    assert_eq!(got, expected);
    // The day of the change holds 25 hours, and was told apart hour by hour.
    assert!(got.values().any(|&n| n == 25), "{got:?}");
    assert!(asked.get() < 12 * 24, "{}", asked.get());
}

#[test]
fn an_offset_with_no_answer_folds_nothing_and_is_not_asked_again() {
    let now = H + HOURLY_KEEP_S + 40 * 86_400;
    let mut h = every_hour(5, now - HOURLY_KEEP_S - 10 * 86_400);
    let before = h.clone();
    let asked = Cell::new(0);
    let none = |_: u64| {
        asked.set(asked.get() + 1);
        None
    };
    assert!(!h.fold_within(now, &none, 16));
    assert_eq!(h, before);
    assert_eq!(asked.get(), 1, "one failure ends the asking");
    assert!(h.fold_within(now, &|_| Some(0), 16));
    assert!(h.sessions["s1"].hours.is_empty());
    assert_eq!(output(&h), 5 * 24);
}

#[test]
fn hours_the_offset_could_not_answer_for_stay_hourly_and_the_rest_fold() {
    let now = H + HOURLY_KEEP_S + 40 * 86_400;
    let end = now - HOURLY_KEEP_S - 10 * 86_400;
    let mut h = every_hour(4, end);
    let first_failure = end - 2 * 86_400;
    // Answers for the cutoff and the oldest days only.
    let at = |s: u64| (s < first_failure || s > end + 86_400).then_some(0);
    assert!(h.fold_within(now, &at, usize::MAX));
    let s = &h.sessions["s1"];
    assert!(!s.days.is_empty());
    assert!(!s.hours.is_empty());
    assert!(s.hours.keys().all(|&hour| hour + 86_400 >= first_failure));
    assert_eq!(output(&h), 4 * 24);
}
