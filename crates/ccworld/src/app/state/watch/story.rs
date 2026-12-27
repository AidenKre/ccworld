//! What happened in a span, worked out from the logbook's entries: who waited and how long,
//! who finished, failed or was stopped, and when ccworld was not looking. One pure function.
//! What counts is said in `ui::watch`.
//!
//! Must not know: the file, the clock, the fleet, how any of it is worded or drawn.

use std::collections::BTreeMap;

use crate::logbook::{Kind, Reading};
use crate::ui::watch::{Happened, LimitHit, Story, Totals, What};

/// The span and the parts of the logbook that was not written.
struct Window<'a> {
    from_ms: u64,
    now_ms: u64,
    closed: &'a [(u64, u64)],
}

impl Window<'_> {
    /// The time of `from..to` that lies in the span and in which ccworld was open.
    fn counted(&self, from: u64, to: u64) -> u64 {
        let (from, to) = (from.max(self.from_ms), to.min(self.now_ms));
        let unseen: u64 = self
            .closed
            .iter()
            .map(|&(a, b)| b.min(to).saturating_sub(a.max(from)))
            .sum();
        to.saturating_sub(from).saturating_sub(unseen)
    }

    fn holds(&self, at_ms: u64) -> bool {
        (self.from_ms..=self.now_ms).contains(&at_ms)
    }
}

/// One session while the entries are walked.
#[derive(Default)]
struct Track {
    /// When the open wait began.
    since: Option<u64>,
    /// How long it waited, once it has waited at all.
    waited: Option<u64>,
    finished: bool,
    failed: bool,
    limited: bool,
    /// The latest event so far: its time, its rank among events of that time, and what.
    latest: Option<(u64, u8, What)>,
    /// What `latest` was before the session left, for when it is resumed.
    before_left: Option<(u64, u8, What)>,
}

impl Track {
    fn event(&mut self, what: What, at_ms: u64, window: &Window) {
        let rank = match what {
            What::Waited => 0,
            What::Left => 2,
            _ => 1,
        };
        if window.holds(at_ms)
            && self
                .latest
                .is_none_or(|(at, r, _)| (at_ms, rank) >= (at, r))
        {
            self.latest = Some((at_ms, rank, what));
        }
    }

    fn end_wait(&mut self, at_ms: u64, window: &Window) {
        let Some(since) = self.since.take() else {
            return;
        };
        let ms = window.counted(since, at_ms);
        if ms > 0 {
            *self.waited.get_or_insert(0) += ms;
            self.event(What::Waited, at_ms, window);
        }
    }

    fn has_left(&self) -> bool {
        matches!(self.latest, Some((_, _, What::Left)))
    }

    /// Takes in the state that followed, which began at `at_ms`.
    fn step(&mut self, kind: Kind, at_ms: u64, window: &Window) {
        if kind == Kind::Blocked {
            self.since.get_or_insert(at_ms);
            return;
        }
        self.end_wait(at_ms, window);
        let (what, flag) = match kind {
            Kind::Finished => (What::Finished, &mut self.finished),
            Kind::Failed => (What::Failed, &mut self.failed),
            Kind::Limited => (What::Limited, &mut self.limited),
            Kind::CutOff => (What::CutOff, &mut self.limited),
            Kind::Left => {
                if !self.has_left() {
                    self.before_left = self.latest;
                }
                return self.event(What::Left, at_ms, window);
            }
            Kind::Arrived if self.has_left() => {
                self.latest = self.before_left;
                return;
            }
            _ => return,
        };
        *flag |= window.holds(at_ms);
        self.event(what, at_ms, window);
    }

    /// The row, when this session waited, failed, was limited or finished in the span. A wait
    /// still open counts up to now and is the latest event, from its own start.
    fn row(mut self, id: &str, window: &Window) -> Option<(Happened, Track)> {
        if let Some(since) = self.since.filter(|since| *since <= window.now_ms) {
            *self.waited.get_or_insert(0) += window.counted(since, window.now_ms);
            self.latest = Some((since, 0, What::Waiting));
        }
        if !(self.waited.is_some() || self.finished || self.failed || self.limited) {
            return None;
        }
        let (at_ms, _, latest) = self.latest?;
        let row = Happened {
            id: id.to_owned(),
            waited_ms: self.waited.unwrap_or(0),
            latest,
            at_ms,
        };
        Some((row, self))
    }
}

/// What happened in the `span_h` hours before `now_ms`, from `reading`, the whole logbook with
/// its entries in the order they were written. `None` when there is no logbook: not one line.
pub(super) fn happened(reading: &Reading, span_h: u64, now_ms: u64) -> Option<Story> {
    if reading.entries.is_empty() && reading.closed == [(0, now_ms)] {
        return None;
    }
    let window = Window {
        from_ms: now_ms.saturating_sub(span_h * 3_600_000),
        now_ms,
        closed: &reading.closed,
    };
    let mut tracks: BTreeMap<&str, Track> = BTreeMap::new();
    let mut limits = Vec::new();
    for entry in &reading.entries {
        if let Some(id) = &entry.id {
            tracks
                .entry(id)
                .or_default()
                .step(entry.kind, entry.at_ms, &window);
        } else if entry.kind == Kind::PlanLimit && window.holds(entry.at_ms) {
            let reset = reading.resets.iter().find(|(at, _)| *at == entry.at_ms);
            limits.push(LimitHit {
                at_ms: entry.at_ms,
                resets_at_s: reset.map(|(_, until)| *until),
            });
        }
    }
    limits.sort_by_key(|hit| hit.at_ms);
    let mut totals = Totals::default();
    let mut rows = Vec::new();
    for (id, track) in tracks {
        let Some((row, track)) = track.row(id, &window) else {
            continue;
        };
        totals.finished += usize::from(track.finished);
        totals.waited += usize::from(track.waited.is_some());
        totals.waited_ms += row.waited_ms;
        totals.failed += usize::from(track.failed);
        totals.limited += usize::from(track.limited);
        rows.push(row);
    }
    rows.sort_by(|a, b| {
        (b.waited_ms, b.at_ms)
            .cmp(&(a.waited_ms, a.at_ms))
            .then_with(|| a.id.cmp(&b.id))
    });
    // What was before the first line is not a gap: nothing is known of it.
    let known_from_ms = reading
        .closed
        .iter()
        .find(|(from, _)| *from == 0)
        .map(|(_, to)| *to)
        .filter(|to| *to > window.from_ms);
    let gaps = reading
        .closed
        .iter()
        .filter(|(from, _)| *from > 0)
        .map(|&(from, to)| (from.max(window.from_ms), to.min(now_ms)))
        .filter(|(from, to)| from < to)
        .collect();
    Some(Story {
        span_h,
        now_ms,
        known_from_ms,
        gaps,
        limits,
        rows,
        totals,
    })
}

#[cfg(test)]
mod tests;
