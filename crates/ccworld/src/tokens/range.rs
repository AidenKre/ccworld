//! The history summed over a range of time, session by session: the rows and the total row of
//! the token table, and the steps `[` and `]` move through. The one place the table's
//! arithmetic lives, so that the keeper's summary can show the same numbers.
//!
//! Pure: no files, no clock, nothing drawn. The local time zone arrives as a function, and is
//! asked about a handful of instants however much history there is, since the caller's answer
//! may run `date`.
//!
//! Must not know: how rows are drawn, sorted by the viewer, or where the history comes from.

use std::collections::BTreeSet;

mod breakdown;
mod detail;
pub use detail::{details, details_hours};

pub use breakdown::{Period, When, breakdown};

use super::{History, Label, OffsetAt, SmallMap, Tally, day_start, local_day};

/// A span of time, as the table counts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Span {
    /// This many hours before the start of the current hour, and the current hour. Of hourly
    /// totals.
    Hours(u64),
    /// This many local days up to and including today. Of day totals and the hours since.
    Days(u64),
    /// Everything there is.
    All,
}

/// The steps in order, each with the label it is shown by.
const STEPS: [(Span, &str); 30] = [
    (Span::Hours(1), "1h"),
    (Span::Hours(2), "2h"),
    (Span::Hours(3), "3h"),
    (Span::Hours(4), "4h"),
    (Span::Hours(5), "5h"),
    (Span::Hours(6), "6h"),
    (Span::Hours(7), "7h"),
    (Span::Hours(8), "8h"),
    (Span::Hours(9), "9h"),
    (Span::Hours(10), "10h"),
    (Span::Hours(11), "11h"),
    (Span::Hours(12), "12h"),
    (Span::Hours(15), "15h"),
    (Span::Hours(18), "18h"),
    (Span::Hours(21), "21h"),
    (Span::Hours(24), "24h"),
    (Span::Hours(48), "2d"),
    (Span::Hours(72), "3d"),
    (Span::Hours(96), "4d"),
    (Span::Hours(120), "5d"),
    (Span::Hours(144), "6d"),
    (Span::Hours(168), "7d"),
    (Span::Days(14), "2w"),
    (Span::Days(21), "3w"),
    (Span::Days(28), "4w"),
    (Span::Days(60), "2mo"),
    (Span::Days(90), "3mo"),
    (Span::Days(180), "6mo"),
    (Span::Days(365), "12mo"),
    (Span::All, "all"),
];

/// One of the thirty steps: 1 h to 12 h by the hour; 15, 18, 21 and 24 h; 2 d to 7 d by the
/// day; 2, 3 and 4 weeks; 2, 3, 6 and 12 months of 60, 90, 180 and 365 days; and all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range(usize);

impl Range {
    /// 5 h.
    pub const DEFAULT: Range = Range(4);

    /// Every step, shortest first.
    pub const ALL: [Range; 30] = {
        let mut all = [Range(0); 30];
        let mut at = 0;
        while at < all.len() {
            all[at] = Range(at);
            at += 1;
        }
        all
    };

    /// The name shown for it: `5h`, `3d`, `2w`, `6mo`, `all`.
    pub fn label(self) -> &'static str {
        STEPS[self.0].1
    }

    /// The step whose [`Range::label`] is `label`; `None` for any other text.
    pub fn named(label: &str) -> Option<Range> {
        Range::ALL.into_iter().find(|range| range.label() == label)
    }

    /// The first instant it sums at `now_s`, in seconds since the epoch: a whole hour, or the
    /// start of a local day. `None` for `all`, which has no beginning.
    pub fn starts_at(self, now_s: u64, offset_at: OffsetAt) -> Option<u64> {
        let window = Window::of(self, now_s, offset_at);
        window.bounded.then_some(window.hours_from_s)
    }

    /// The next longer step; the longest stays.
    #[must_use]
    pub fn next(self) -> Range {
        Range((self.0 + 1).min(STEPS.len() - 1))
    }

    /// The next shorter step; the shortest stays.
    #[must_use]
    pub fn prev(self) -> Range {
        Range(self.0.saturating_sub(1))
    }

    /// How many hours before the current one it reaches, for a range summed from hours; its
    /// hours then number one more than this.
    pub fn hours_back(self) -> Option<u64> {
        match STEPS[self.0].0 {
            Span::Hours(n) => Some(n),
            _ => None,
        }
    }

    /// Whether it is summed from hourly totals, as every range up to 7 days is.
    pub fn hourly(self) -> bool {
        matches!(STEPS[self.0].0, Span::Hours(_))
    }
}

/// One row of the table: a session, or the total.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The session's id; empty in the total row.
    pub session: String,
    /// Who it is.
    pub label: Label,
    /// A window is open on it now.
    pub live: bool,
    /// Its totals in the range.
    pub tally: Tally,
    /// Its part of all output in the range, in thousandths; `None` when nothing was output.
    pub share_permille: Option<u16>,
    /// Cold requests as a part of those counted, in thousandths; `None` when none were counted.
    pub cold_permille: Option<u16>,
}

/// The table for one range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    /// The sessions with something in the range, most output first, then by id.
    pub rows: Vec<Row>,
    /// The sum of the rows.
    pub total: Row,
    /// How far back the history goes, in seconds since the epoch; `None` for an empty one.
    pub covers_from_s: Option<u64>,
    /// The range reaches back before the history does, so its totals are of less time than its
    /// name says.
    pub short: bool,
}

/// Where a range begins.
struct Window {
    /// Hourly totals from this instant on, in seconds since the epoch.
    hours_from_s: u64,
    /// Hourly totals before this instant only.
    hours_until_s: u64,
    /// Day totals from this local day on, if the range takes day totals.
    days_from: Option<i64>,
    /// Whether the range has a beginning at all.
    bounded: bool,
}

impl Window {
    /// The hours from `from_s` up to `until_s`, and no day totals.
    fn hours_between(from_s: u64, until_s: u64) -> Window {
        Window {
            hours_from_s: from_s,
            hours_until_s: until_s,
            days_from: None,
            bounded: true,
        }
    }

    /// The buckets of a session's `hours` and `days` that fall in the window.
    fn parts<'a, V>(
        &self,
        hours: &'a SmallMap<u64, V>,
        days: &'a SmallMap<i64, V>,
    ) -> impl Iterator<Item = &'a V> {
        let hours = hours.range(self.hours_from_s..self.hours_until_s);
        let first = self.days_from.into_iter();
        let since = first.flat_map(move |day| days.range(day..).map(|(_, part)| part));
        hours.map(|(_, part)| part).chain(since)
    }

    /// The window of `range` at `now_s`: a call or two of `offset_at`, never one for each
    /// bucket.
    fn of(range: Range, now_s: u64, offset_at: OffsetAt) -> Window {
        let hour = now_s / 3600 * 3600;
        match STEPS[range.0].0 {
            Span::Hours(n) => Window {
                hours_from_s: hour.saturating_sub(n * 3600),
                hours_until_s: u64::MAX,
                days_from: None,
                bounded: true,
            },
            Span::Days(n) => {
                let first = local_day(now_s, offset_at).saturating_sub_unsigned(n - 1);
                Window {
                    hours_from_s: day_start(first, offset_at),
                    hours_until_s: u64::MAX,
                    days_from: Some(first),
                    bounded: true,
                }
            }
            Span::All => Window {
                hours_from_s: 0,
                hours_until_s: u64::MAX,
                days_from: Some(i64::MIN),
                bounded: false,
            },
        }
    }
}

/// Sums `history` over `range` at `now_s` into a [`Table`]. `live` holds the ids of the
/// sessions with a window open. A session with nothing in the range is left out; ended
/// sessions and the keeper are in.
pub fn query(
    history: &History,
    range: Range,
    now_s: u64,
    live: &BTreeSet<String>,
    offset_at: OffsetAt,
) -> Table {
    sum(
        history,
        &Window::of(range, now_s, offset_at),
        live,
        offset_at,
    )
}

/// Sums the hourly totals of `history` from `from_s` up to `until_s` into a [`Table`], as
/// [`query`] does for a range. An hour counts when it starts in `from_s..until_s`, so a bound
/// that is not a whole hour takes in the hour it falls in, or leaves it out, accordingly. Day
/// totals are never summed: a caller that needs time already folded into days uses [`query`].
pub fn query_hours(
    history: &History,
    from_s: u64,
    until_s: u64,
    live: &BTreeSet<String>,
    offset_at: OffsetAt,
) -> Table {
    let window = Window::hours_between(from_s, until_s);
    sum(history, &window, live, offset_at)
}

/// Sums `history` over `window`; see [`query`].
fn sum(history: &History, window: &Window, live: &BTreeSet<String>, offset_at: OffsetAt) -> Table {
    let mut rows = Vec::new();
    let mut total = Tally::default();
    for (id, session) in &history.sessions {
        let mut tally = Tally::default();
        for part in window.parts(&session.hours, &session.days) {
            tally.add(part);
        }
        if tally == Tally::default() {
            continue;
        }
        total.add(&tally);
        rows.push((id, &session.label, tally));
    }
    rows.sort_by(|a, b| b.2.counts.output.cmp(&a.2.counts.output).then(a.0.cmp(b.0)));
    let all_output = total.counts.output;
    let row = |session: &str, label: &Label, live: bool, tally: Tally| Row {
        session: session.to_owned(),
        label: label.clone(),
        live,
        share_permille: permille(tally.counts.output, all_output),
        cold_permille: permille(tally.cold, tally.counted),
        tally,
    };
    let rows = rows
        .into_iter()
        .map(|(id, label, tally)| row(id, label, live.contains(id), tally))
        .collect();
    let covers_from_s = history.earliest_s(offset_at);
    Table {
        rows,
        total: row("", &Label::default(), false, total),
        short: window.bounded && covers_from_s.is_some_and(|from| window.hours_from_s < from),
        covers_from_s,
    }
}

/// `part` of `whole` in thousandths, rounded to the nearest; `None` when `whole` is 0.
pub(crate) fn permille(part: u64, whole: u64) -> Option<u16> {
    if whole == 0 {
        return None;
    }
    let scaled = (u128::from(part) * 1000 + u128::from(whole) / 2) / u128::from(whole);
    Some(u16::try_from(scaled).unwrap_or(u16::MAX))
}

#[cfg(test)]
mod tests;
