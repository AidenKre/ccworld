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
        cwd: None,
        model: None,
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

/// Sydney in 2026: +11 h until 2026-04-04T16:00Z, +10 h until 2026-10-03T16:00Z, then +11 h.
fn sydney_2026(s: u64) -> i32 {
    if (1_775_318_400..1_791_043_200).contains(&s) {
        36_000
    } else {
        39_600
    }
}

#[test]
fn a_local_day_starts_when_the_clock_says_midnight_on_a_day_of_a_clock_change() {
    // 2026-04-05: the clocks go back at 03:00, after midnight, which began at 13:00Z of the 4th.
    assert_eq!(day_start(20_548, &sydney_2026), 1_775_307_600);
    // The day before the change and the day after are whole days of one offset.
    assert_eq!(day_start(20_547, &sydney_2026), 1_775_307_600 - 86_400);
    assert_eq!(day_start(20_549, &sydney_2026), 1_775_307_600 + 25 * 3600);
    // 2026-10-04: the clocks go forward at 02:00, after midnight, which began at 14:00Z of the 3rd.
    assert_eq!(day_start(20_730, &sydney_2026), 1_791_036_000);
    assert_eq!(day_start(20_731, &sydney_2026), 1_791_036_000 + 23 * 3600);
    // A zone with no change is as before.
    assert_eq!(day_start(20_000, &|_| -18_000), 20_000 * 86_400 + 18_000);
    assert_eq!(day_start(20_000, &|_| 0), 20_000 * 86_400);
}

#[test]
fn a_midnight_that_the_clocks_skip_starts_the_day_where_they_jump() {
    // Local clocks go from 00:00 straight to 01:00 at 20 000 days UTC.
    let jump = 20_000 * 86_400;
    let at = move |s: u64| if s < jump { 0 } else { 3600 };
    assert_eq!(day_start(20_000, &at), jump);
    assert_eq!(day_start(20_001, &at), jump + 86_400 - 3600);
}

#[test]
fn a_midnight_that_happens_twice_starts_the_day_at_the_first() {
    // Local clocks go from 01:00 back to 00:00 at 20 000 days UTC: 00:00 is read at 23:00Z of
    // the day before, and again at 00:00Z.
    let back = 20_000 * 86_400;
    let at = move |s: u64| if s < back { 3600 } else { 0 };
    assert_eq!(day_start(20_000, &at), back - 3600);
}

#[test]
fn a_range_of_days_counts_the_hour_after_midnight_on_a_day_of_a_clock_change() {
    use std::collections::BTreeSet;

    use crate::tokens::range::{Range, query};
    // Local midnight of 2026-04-05 is 13:00Z of the 4th; its first hour holds 7 tokens.
    let mut h = History::default();
    h.add("s1", &reply(1_775_307_600));
    h.sessions
        .get_mut("s1")
        .unwrap()
        .hours
        .values_mut()
        .for_each(|t| t.counts.output = 7);
    // 2026-04-18T06:00Z is the afternoon of the 18th: the fourteenth day back is the 5th.
    let now = 1_776_492_000;
    let fortnight = *Range::ALL.iter().find(|r| r.label() == "2w").unwrap();
    let table = query(&h, fortnight, now, &BTreeSet::new(), &sydney_2026);
    assert_eq!(table.total.tally.counts.output, 7);
}

/// What [`History::fold_within`] was before it kept its hours in one reused buffer: a set of
/// each session's hours, and a set of hours for each day.
fn fold_within_reference(
    history: &mut History,
    now_s: u64,
    offset_at: TryOffsetAt,
    lookups: usize,
) -> bool {
    fn old_hours(session: &SessionHistory, settled: u64) -> BTreeSet<u64> {
        let tallies = session.hours.range(..settled).map(|(h, _)| *h);
        let details = session.hour_detail.range(..settled).map(|(h, _)| *h);
        tallies.chain(details).collect()
    }
    let keep_from = now_s.saturating_sub(HOURLY_KEEP_S);
    let settled = keep_from.saturating_add(2 * 86_400);
    let mut per_day: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
    for hour in history
        .sessions
        .values()
        .flat_map(|s| old_hours(s, settled))
    {
        per_day.entry(hour / 86_400).or_default().insert(hour);
    }
    let mut asker = Asker {
        offset_at,
        left: lookups,
        failed: false,
        known: BTreeMap::new(),
        crowded: per_day
            .into_iter()
            .filter(|(_, hours)| hours.len() > 2)
            .map(|(day, _)| day)
            .collect(),
        days: BTreeMap::new(),
    };
    let cutoff_hour = keep_from / 3600 * 3600;
    let Some(cutoff_offset) = asker.at(cutoff_hour) else {
        return false;
    };
    let cutoff_day = local_day_by(cutoff_hour, cutoff_offset);
    let mut folded = false;
    for session in history.sessions.values_mut() {
        for hour in old_hours(session, settled) {
            let Some(offset) = asker.of_hour(hour) else {
                continue;
            };
            if local_day_by(hour, offset) >= cutoff_day {
                continue;
            }
            let day = local_day_by(hour, offset);
            if let Some(tally) = session.hours.remove(&hour) {
                session.days.entry(day).or_default().add(&tally);
                folded = true;
            }
            if let Some(detail) = session.hour_detail.remove(&hour) {
                session.day_detail.entry(day).or_default().add(&detail);
                folded = true;
            }
        }
    }
    folded
}

/// A deterministic stream of numbers.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

/// Sessions with tallies, details or both in hours around the band that cannot fold yet, and
/// some far older.
fn random_history(rng: &mut Rng, now: u64) -> History {
    let mut h = History::default();
    let first = (now - HOURLY_KEEP_S) / 3600 - 3 * 24;
    for n in 0..rng.below(30) {
        let session = h.sessions.entry(format!("s{n:02}")).or_default();
        for _ in 0..rng.below(14) {
            let hour = match rng.below(6) {
                0 => first - rng.below(24 * 30),
                _ => first + rng.below(24 * 8),
            } * 3600;
            if rng.below(3) != 0 {
                session.hours.entry(hour).or_default().counts.output = 1 + rng.below(9);
            }
            if rng.below(3) != 0 {
                session.hour_detail.entry(hour).or_default().requests = 1 + rng.below(9);
            }
        }
    }
    h
}

#[test]
fn folding_with_the_hours_in_one_buffer_does_what_the_sets_did_and_asks_the_same_questions() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut folded_any = 0;
    for _ in 0..300 {
        let mut now = H + HOURLY_KEEP_S + 30 * 86_400 + rng.below(86_400);
        let (mut new, mut old) = (random_history(&mut rng, now), History::default());
        old.clone_from(&new);
        let change = now - HOURLY_KEEP_S - rng.below(5 * 86_400);
        let (asked_new, asked_old) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
        let fail = rng.below(5);
        let zone = move |s: u64| {
            (fail == 0 || s / 3600 % 11 != fail).then_some(if s < change { 39_600 } else { 36_000 })
        };
        let logged = |log: &RefCell<Vec<(u64, Option<i32>)>>| log.borrow().clone();
        for pass in 0..3 {
            let lookups = [0, 1, 2, 5, 16, 40, usize::MAX]
                .get(usize::try_from(rng.below(7)).unwrap())
                .copied()
                .unwrap();
            let ask = |log: &RefCell<Vec<(u64, Option<i32>)>>, s: u64| {
                let answer = zone(s);
                log.borrow_mut().push((s, answer));
                answer
            };
            let got = new.fold_within(now, &|s| ask(&asked_new, s), lookups);
            let want = fold_within_reference(&mut old, now, &|s| ask(&asked_old, s), lookups);
            assert_eq!(got, want, "pass {pass}");
            assert_eq!(new, old, "pass {pass}");
            assert_eq!(logged(&asked_new), logged(&asked_old), "pass {pass}");
            folded_any += usize::from(got);
            now += 3600 * (1 + rng.below(30));
        }
    }
    assert!(folded_any > 100, "{folded_any}");
}

#[test]
fn an_hour_with_a_tally_and_a_detail_is_folded_once_and_a_session_with_only_one_of_them_folds() {
    let now = H + HOURLY_KEEP_S + 20 * 86_400;
    // Noon, so that the hours either side of it are of its day.
    let old = (now - HOURLY_KEEP_S) / 86_400 * 86_400 + 12 * 3600 - 5 * 86_400;
    let mut h = History::default();
    let both = h.sessions.entry("both".into()).or_default();
    both.hours.entry(old).or_default().counts.output = 3;
    both.hour_detail.entry(old).or_default().requests = 4;
    both.hour_detail.entry(old - 3600).or_default().requests = 1;
    h.sessions
        .entry("tally".into())
        .or_default()
        .hours
        .entry(old + 3600)
        .or_default()
        .counts
        .output = 5;
    assert!(h.fold(now, &|_| 0));
    let day = local_day_by(old, 0);
    let both = &h.sessions["both"];
    assert!(both.hours.is_empty() && both.hour_detail.is_empty());
    assert_eq!(both.days.get(&day).unwrap().counts.output, 3);
    assert_eq!(both.day_detail.get(&day).unwrap().requests, 5);
    assert_eq!(h.sessions["tally"].days.get(&day).unwrap().counts.output, 5);
}
