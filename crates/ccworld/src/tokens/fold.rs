//! Moving hourly totals into local days once they are older than [`HOURLY_KEEP_S`], and the
//! earliest time the history covers.
//!
//! Must not know: files, the clock, how the local offset is found.

use std::collections::{BTreeMap, BTreeSet};

use super::{HOURLY_KEEP_S, History, SessionHistory};

/// The UTC offset in seconds in force at an instant given in seconds since the epoch.
pub type OffsetAt<'a> = &'a dyn Fn(u64) -> i32;

/// As [`OffsetAt`], for an answer that may not be had: `date` failed or was not asked.
pub type TryOffsetAt<'a> = &'a dyn Fn(u64) -> Option<i32>;

/// How many instants one fold asks about at the most when asking is slow: a few days of
/// hours, each answer a spawned `date` of about 5 ms, held to under a tenth of a second.
pub const FOLD_LOOKUPS: usize = 16;

/// Asks `offset_at` about each instant once, at most `left` times in all, and not again after
/// an answer it could not give: what was not answered stays hourly until a later fold.
struct Asker<'a> {
    offset_at: TryOffsetAt<'a>,
    left: usize,
    failed: bool,
    known: BTreeMap<u64, i32>,
    /// The UTC days with more than two hours to place: sampling pays for those.
    crowded: BTreeSet<u64>,
    /// By crowded UTC day: the one offset the whole day has, or `None` where it changes.
    days: BTreeMap<u64, Option<i32>>,
}

impl Asker<'_> {
    fn at(&mut self, s: u64) -> Option<i32> {
        if let Some(&offset) = self.known.get(&s) {
            return Some(offset);
        }
        if self.failed || self.left == 0 {
            return None;
        }
        self.left -= 1;
        let offset = (self.offset_at)(s);
        self.failed = offset.is_none();
        self.known.insert(s, offset?);
        offset
    }

    /// The offset at the hour starting at `hour`. A zone changes its offset at most once in a
    /// day, so a day that has the same offset at its first and its last hour has it all
    /// through, and costs two answers instead of up to twenty-four. A day with fewer hours
    /// than that to place is asked about hour by hour.
    fn of_hour(&mut self, hour: u64) -> Option<i32> {
        let day = hour / 86_400;
        if !self.crowded.contains(&day) {
            return self.at(hour);
        }
        let whole = if let Some(whole) = self.days.get(&day) {
            *whole
        } else {
            let (first, last) = (self.at(day * 86_400)?, self.at(day * 86_400 + 82_800)?);
            let whole = (first == last).then_some(first);
            self.days.insert(day, whole);
            whole
        };
        whole.map_or_else(|| self.at(hour), Some)
    }
}

impl History {
    /// Folds into day totals every hour whose local day ends before `now_s` less
    /// [`HOURLY_KEEP_S`], asking `offset_at` as often as it takes. See [`History::fold_within`].
    pub fn fold(&mut self, now_s: u64, offset_at: OffsetAt) -> bool {
        self.fold_within(now_s, &|s| Some(offset_at(s)), usize::MAX)
    }

    /// Folds into day totals every hour whose local day ends before `now_s` less
    /// [`HOURLY_KEEP_S`]. An hour belongs to the local day of its start, by the offset in
    /// force then, so a day of a clock change holds 23 or 25 hours. A day already folded is
    /// added to, never replaced. Whether any hour was folded.
    ///
    /// `offset_at` runs `date`, so it is asked about at most `lookups` instants, oldest first,
    /// and no more after the first time it has no answer. An hour it was not asked about, or
    /// could not answer for, stays hourly and is folded by a later call; nothing is ever
    /// folded by a guessed offset.
    pub fn fold_within(&mut self, now_s: u64, offset_at: TryOffsetAt, lookups: usize) -> bool {
        let keep_from = now_s.saturating_sub(HOURLY_KEEP_S);
        // A local day is at most one day from the UTC one, so an hour two days past the cutoff
        // is never before the cutoff day.
        let settled = keep_from.saturating_add(2 * 86_400);
        // Each session's band hours go through this one buffer, which keeps the one allocation.
        let mut band = Vec::new();
        let mut distinct: Vec<u64> = Vec::new();
        for session in self.sessions.values() {
            old_hours(session, settled, &mut band);
            for hour in &band {
                if let Err(at) = distinct.binary_search(hour) {
                    distinct.insert(at, *hour);
                }
            }
        }
        let mut asker = Asker {
            offset_at,
            left: lookups,
            failed: false,
            known: BTreeMap::new(),
            crowded: distinct
                .chunk_by(|a, b| a / 86_400 == b / 86_400)
                .filter(|hours| hours.len() > 2)
                .filter_map(|hours| Some(hours.first()? / 86_400))
                .collect(),
            days: BTreeMap::new(),
        };
        // The cutoff is asked about at the start of its hour, so that a caller that remembers
        // the offsets runs `date` once an hour for it, not once a second.
        let cutoff_hour = keep_from / 3600 * 3600;
        let Some(cutoff_offset) = asker.at(cutoff_hour) else {
            return false;
        };
        let cutoff_day = local_day_by(cutoff_hour, cutoff_offset);
        let mut folded = false;
        for session in self.sessions.values_mut() {
            old_hours(session, settled, &mut band);
            for &hour in &band {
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

    /// The earliest instant with totals, in seconds since the epoch: the start of the first
    /// hour, or of the first local day.
    pub fn earliest_s(&self, offset_at: OffsetAt) -> Option<u64> {
        // The earliest day over all sessions first, so that the time zone is asked about one
        // day however many sessions there are: each answer may be a spawned `date`.
        let day = self
            .sessions
            .values()
            .filter_map(|session| session.days.keys().next().copied())
            .min()
            .map(|day| day_start(day, offset_at));
        let hour = self
            .sessions
            .values()
            .filter_map(|session| session.hours.keys().next().copied())
            .min();
        day.into_iter().chain(hour).min()
    }
}

/// Puts in `out` the hours of `session` before `settled` that hold a tally or a detail,
/// oldest first and each once.
fn old_hours(session: &SessionHistory, settled: u64, out: &mut Vec<u64>) {
    out.clear();
    out.extend(session.hours.range(..settled).map(|(h, _)| *h));
    let tallies = out.len();
    out.extend(session.hour_detail.range(..settled).map(|(h, _)| *h));
    // Each map is in order and holds an hour once; only two together can need sorting.
    if tallies > 0 && out.len() > tallies {
        out.sort_unstable();
        out.dedup();
    }
}

/// The local date of instant `s`, as days since 1970-01-01.
pub fn local_day(s: u64, offset_at: OffsetAt) -> i64 {
    local_day_by(s, offset_at(s))
}

/// The local date of instant `s` where the offset is `offset` seconds.
pub(super) fn local_day_by(s: u64, offset: i32) -> i64 {
    let local = i64::try_from(s)
        .unwrap_or(i64::MAX)
        .saturating_add(i64::from(offset));
    local.div_euclid(86_400)
}

/// When local date `day` began, in seconds since the epoch: the first instant at which the
/// clock reads its midnight. The offset in force then is not the one at the UTC midnight, on a
/// day the clocks change. Offsets run from -12 h to +14 h, so the instant lies within that of
/// its reading; where the two ends differ it is the offset that still holds at the instant it
/// gives. A midnight read twice (clocks set back) is the first reading; one that is skipped
/// (clocks set forward) is where the clocks jump.
pub fn day_start(day: i64, offset_at: OffsetAt) -> u64 {
    let reading = day.saturating_mul(86_400);
    let offset = |shift: i64| i64::from(offset_at(secs(reading.saturating_add(shift))));
    let (earlier, later) = (offset(-14 * 3600), offset(12 * 3600));
    let (first, second) = (reading - earlier, reading - later);
    let holds = |instant: i64, wanted: i64| offset(instant - reading) == wanted;
    if earlier == later {
        return secs(first);
    }
    secs(match (holds(first, earlier), holds(second, later)) {
        (true, true) => first.min(second),
        (false, true) => second,
        _ => first,
    })
}

/// `s` as seconds since the epoch, 0 before it.
fn secs(s: i64) -> u64 {
    u64::try_from(s).unwrap_or(0)
}

#[cfg(test)]
mod tests;
