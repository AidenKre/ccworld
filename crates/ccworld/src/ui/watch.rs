//! The watch: what happened in the last hours, session by session, as a box over an already
//! composed frame. Here are what it is told, the span and row chosen and what each key does.
//!
//! What counts, from the logbook (docs/decisions/0188): waiting is `blocked` and nothing else,
//! from the time that state began to the session's next state. A session that arrived is at
//! rest. A finished turn stays one that happened after it turns to idle, which is what looking
//! at it does. Time in which ccworld was not open is never counted.
//!
//! Must not know: the logbook or its file, how a window is switched to, terminal bytes.

mod draw;
mod words;

use ccworld_term::Key;

use crate::model::types::Activity;
use crate::tokens::Label;
use crate::ui::text::LocalTime;
use crate::ui::tokens::who;

/// The spans `[` and `]` step through, in hours.
const SPANS_H: [u64; 4] = [1, 4, 12, 24];
/// Where in [`SPANS_H`] the box opens: 12 hours.
const FIRST_SPAN: usize = 2;

/// What a session's latest event in the span was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    /// A wait that is still open, since its start.
    Waiting,
    /// A wait that ended with the session going on.
    Waited,
    /// Its last request failed.
    Failed,
    /// A plan limit stopped it.
    Limited,
    /// The limit lifted and it did not go on.
    CutOff,
    /// Its turn ended.
    Finished,
    /// It ended.
    Left,
}

/// One session that waited, failed, was limited or finished in the span.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Happened {
    /// The session's id.
    pub id: String,
    /// How long it waited for the person within the span, in milliseconds.
    pub waited_ms: u64,
    /// Its latest event.
    pub latest: What,
    /// When that was, in milliseconds since the epoch.
    pub at_ms: u64,
}

/// A plan limit hit in the span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitHit {
    /// When it was logged, in milliseconds since the epoch.
    pub at_ms: u64,
    /// When it resets, in seconds since the epoch, when known.
    pub resets_at_s: Option<u64>,
}

/// How many sessions did what in the span.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    /// Sessions that finished a turn.
    pub finished: usize,
    /// Sessions that waited for the person.
    pub waited: usize,
    /// How long they waited in all, in milliseconds.
    pub waited_ms: u64,
    /// Sessions that had a request fail.
    pub failed: usize,
    /// Sessions that a plan limit stopped.
    pub limited: usize,
}

/// What happened in a span.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Story {
    /// How many hours the span is.
    pub span_h: u64,
    /// When it ends, the time of the reading, in milliseconds since the epoch.
    pub now_ms: u64,
    /// Where the logbook starts, when that is after the span does.
    pub known_from_ms: Option<u64>,
    /// The parts of the span in which ccworld was not open, as (from, to).
    pub gaps: Vec<(u64, u64)>,
    /// The plan limits hit, oldest first.
    pub limits: Vec<LimitHit>,
    /// The sessions, longest waited first, then latest event first.
    pub rows: Vec<Happened>,
    /// The sums of the rows.
    pub totals: Totals,
}

/// What the caller tells the box about the world around it.
pub struct WatchView<'a> {
    /// What happened; `None` when there is no logbook to tell it from.
    pub story: Option<&'a Story>,
    /// Who a session is and what it does now; no activity for one that has ended.
    pub session: &'a dyn Fn(&str) -> (Label, Option<Activity>),
    /// How times are written.
    pub local: LocalTime<'a>,
}

/// What a key did to the box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WatchAction {
    /// Nothing the caller needs to act on.
    None,
    /// The box should close.
    Close,
    /// The span changed: what happened has to be worked out again.
    Span,
    /// The window of this session should be switched to, if it still runs.
    Go(String),
}

/// The open box.
#[derive(Debug)]
pub struct WatchScreen {
    /// Where in [`SPANS_H`] the span is.
    span: usize,
    /// The chosen session, by id so that it stays chosen as the order changes.
    pick: Option<String>,
    /// The person chose `pick` with `j` or `k`; else it is the row that was shown as marked.
    by_hand: bool,
    /// The first row shown, as a position in the order.
    top: usize,
    /// A reason to show in place of the keys until the next key.
    note: Option<String>,
}

impl WatchScreen {
    /// Opens on the last 12 hours, with the first row chosen.
    #[must_use]
    pub fn open() -> WatchScreen {
        WatchScreen {
            span: FIRST_SPAN,
            pick: None,
            by_hand: false,
            top: 0,
            note: None,
        }
    }

    /// The span being shown, in hours.
    #[must_use]
    pub fn span_h(&self) -> u64 {
        SPANS_H[self.span]
    }

    /// Says in place of the keys that `session`, which is `label`, has no window left.
    pub fn say_ended(&mut self, session: &str, label: &Label) {
        let who = who(session, label, 40);
        self.note = Some(format!("{who} has ended: there is no window to go to"));
    }

    /// Where the chosen row stands among `rows`; the first when none is chosen or it has left.
    fn at(&self, rows: &[Happened]) -> usize {
        let pick = self.pick.as_deref();
        rows.iter()
            .position(|row| Some(row.id.as_str()) == pick)
            .unwrap_or(0)
    }

    /// Applies one key to `rows`, as last shown.
    pub fn key(&mut self, k: Key, rows: &[Happened]) -> WatchAction {
        self.note = None;
        match k {
            Key::Esc | Key::Char('w' | 'q') => return WatchAction::Close,
            Key::Char('[') => return self.step_span(self.span.saturating_sub(1)),
            Key::Char(']') => return self.step_span((self.span + 1).min(SPANS_H.len() - 1)),
            Key::Char('j') | Key::Down => self.step(rows, 1),
            Key::Char('k') | Key::Up => self.step(rows, -1),
            Key::Enter => {
                if let Some(row) = rows.get(self.at(rows)) {
                    return WatchAction::Go(row.id.clone());
                }
            }
            _ => {}
        }
        WatchAction::None
    }

    /// Takes the span at `to`; the ends stay, and ask for nothing.
    fn step_span(&mut self, to: usize) -> WatchAction {
        if to == self.span {
            return WatchAction::None;
        }
        self.span = to;
        // A new span starts at its top row, unless the person chose one.
        if !self.by_hand {
            self.pick = None;
        }
        WatchAction::Span
    }

    /// Chooses the row `by` places down (negative: up); the ends stay.
    fn step(&mut self, rows: &[Happened], by: isize) {
        let to = self.at(rows).saturating_add_signed(by);
        if let Some(row) = rows.get(to.min(rows.len().saturating_sub(1))) {
            self.pick = Some(row.id.clone());
            self.by_hand = true;
        }
    }
}

#[cfg(test)]
mod tests;
