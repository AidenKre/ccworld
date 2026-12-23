//! The [`Detail`] of each session summed over the same windows as the table's rows, for
//! `tokens --json`; the table itself never sums it, so drawing allocates nothing for models.
//!
//! Must not know: files, the clock, JSON, how a window was chosen.

use std::collections::BTreeMap;

use super::{OffsetAt, Range, Window};
use crate::tokens::{Detail, History};

/// The detail of each session over `range` at `now_s`, summed from the same buckets as
/// [`super::query`] sums its rows from. A session with no detail in the range is left out.
pub fn details(
    history: &History,
    range: Range,
    now_s: u64,
    offset_at: OffsetAt,
) -> BTreeMap<String, Detail> {
    sum(history, &Window::of(range, now_s, offset_at))
}

/// The detail of each session from `from_s` up to `until_s`, summed from the same hours as
/// [`super::query_hours`] sums its rows from.
pub fn details_hours(history: &History, from_s: u64, until_s: u64) -> BTreeMap<String, Detail> {
    let window = Window::hours_between(from_s, until_s);
    sum(history, &window)
}

fn sum(history: &History, window: &Window) -> BTreeMap<String, Detail> {
    let mut out = BTreeMap::new();
    for (id, session) in &history.sessions {
        let mut detail = Detail::default();
        for part in window.parts(&session.hour_detail, &session.day_detail) {
            detail.add(part);
        }
        if detail != Detail::default() {
            out.insert(id.clone(), detail);
        }
    }
    out
}

#[cfg(test)]
mod tests;
