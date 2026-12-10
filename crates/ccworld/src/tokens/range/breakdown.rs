//! One session's totals in a range, period by period: by the hour for the ranges that are
//! summed from hours, by the local day for longer ones. What the usage table's detail shows.
//!
//! Pure like the rest of [`range`](super): no files, no clock; the zone arrives as a function.
//!
//! Must not know: how a period is written out or drawn.

use std::collections::BTreeMap;

use super::{Range, Window, permille};
use crate::tokens::{History, OffsetAt, Tally};

/// When a period was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// The hour that began at `start_s` seconds since the epoch, with the offset from UTC
    /// (seconds east) in force then.
    Hour {
        /// The start of the hour, UTC.
        start_s: u64,
        /// Seconds east of UTC at that time.
        offset_s: i32,
    },
    /// The local date, as days since 1970-01-01.
    Day(i64),
}

/// One period of a session's range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Period {
    /// When it was.
    pub when: When,
    /// The session's totals in it.
    pub tally: Tally,
    /// Its part of the session's output in the whole range, in thousandths; `None` when the
    /// range holds no output.
    pub share_permille: Option<u16>,
    /// Cold requests as a part of those counted, in thousandths; `None` when none were counted.
    pub cold_permille: Option<u16>,
}

/// The offsets for the hours of one range, found with a handful of questions to the zone
/// however many hours there are: asked at the first hour and the last, and, if they differ, by
/// halving between them for the hour the offset changed at. One clock change in a range is
/// assumed, as a week or a year holds at most one in a stretch this short.
struct Zone {
    /// The offset before `change_s`, and for every hour when there is no change.
    before: i32,
    /// The offset from `change_s` on.
    after: i32,
    /// The first hour that has the later offset; `None` when the offset never changed.
    change_s: Option<u64>,
}

impl Zone {
    fn of(starts: &[u64], offset_at: OffsetAt) -> Zone {
        let (Some(&first), Some(&last)) = (starts.first(), starts.last()) else {
            return Zone {
                before: 0,
                after: 0,
                change_s: None,
            };
        };
        let (before, after) = (offset_at(first), offset_at(last));
        // One change in range is assumed, so the hours with the earlier offset come first and
        // the first hour that differs from `before` is found by halving. The first hour is
        // known to have `before` and the last `after`, so the search leaves both out. Every
        // step drops the probed hour or the upper half, so the loop ends whatever the split.
        let change_s = if before == after {
            None
        } else {
            let mut rest = starts
                .get(1..)
                .and_then(<[u64]>::split_last)
                .map_or(&[][..], |p| p.1);
            let mut found = last;
            while let (lower, [probe, above @ ..]) = rest.split_at(rest.len() / 2) {
                if offset_at(*probe) == before {
                    rest = above;
                } else {
                    found = *probe;
                    rest = lower;
                }
            }
            Some(found)
        };
        Zone {
            before,
            after,
            change_s,
        }
    }

    fn at(&self, s: u64) -> i32 {
        match self.change_s {
            Some(change) if s >= change => self.after,
            _ => self.before,
        }
    }
}

/// The local date of instant `s` where the offset is `offset` seconds.
fn day_of(s: u64, offset: i32) -> i64 {
    let local = i64::try_from(s)
        .unwrap_or(i64::MAX)
        .saturating_add(i64::from(offset));
    local.div_euclid(86_400)
}

/// The periods of `session` in `range` at `now_s`, newest first, with the ones that hold
/// nothing left out. Hours for a range summed from hours, local days for the others. Empty
/// when the session is not in `history`.
pub fn breakdown(
    history: &History,
    session: &str,
    range: Range,
    now_s: u64,
    offset_at: OffsetAt,
) -> Vec<Period> {
    let Some(found) = history.sessions.get(session) else {
        return Vec::new();
    };
    let window = Window::of(range, now_s, offset_at);
    let hours: Vec<(u64, &Tally)> = found
        .hours
        .range(window.hours_from_s..)
        .map(|(start, tally)| (*start, tally))
        .collect();
    let starts: Vec<u64> = hours.iter().map(|h| h.0).collect();
    let zone = Zone::of(&starts, offset_at);
    let mut periods: Vec<(When, Tally)> = if range.hourly() {
        let hour = |&(start_s, tally): &(u64, &Tally)| {
            let offset_s = zone.at(start_s);
            (When::Hour { start_s, offset_s }, *tally)
        };
        hours.iter().rev().map(hour).collect()
    } else {
        let mut days: BTreeMap<i64, Tally> = BTreeMap::new();
        for (day, tally) in window
            .days_from
            .iter()
            .flat_map(|&from| found.days.range(from..))
        {
            days.entry(*day).or_default().add(tally);
        }
        for &(start, tally) in &hours {
            days.entry(day_of(start, zone.at(start)))
                .or_default()
                .add(tally);
        }
        days.into_iter()
            .rev()
            .map(|(day, tally)| (When::Day(day), tally))
            .collect()
    };
    periods.retain(|(_, tally)| *tally != Tally::default());
    let output = periods
        .iter()
        .fold(0u64, |sum, (_, t)| sum.saturating_add(t.counts.output));
    periods
        .into_iter()
        .map(|(when, tally)| Period {
            when,
            share_permille: permille(tally.counts.output, output),
            cold_permille: permille(tally.cold, tally.counted),
            tally,
        })
        .collect()
}

#[cfg(test)]
mod tests;
