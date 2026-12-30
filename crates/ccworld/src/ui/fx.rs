//! When each ship effect started, by session: maps a session to the plain numbers of
//! `world::effects::ShipFx`.
//!
//! An effect starts when ccworld first sees it, not at the event's own time: a rate-limit
//! error can turn into `Error` up to a minute after its line and transcripts are read once a
//! second, so event time would cut flares and sweeps short. What is already there on the
//! first look is old, so nothing replays for what happened before ccworld opened, and the
//! same goes for the first look after a [`FxClock::settle`].
//!
//! Must not know: pixels, files.

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use crate::model::types::{Activity, FleetView, Session};
use crate::world::dory::Crew;
use crate::world::effects::{OLD_MS, ShipFx};
use crate::world::scrap;

/// Tokens per minute from which there is a catch at all: one a second.
const CATCH_SLOW: u32 = 60;
/// Tokens per minute from which the catch is steady: 30 a second.
pub const CATCH_STEADY: u32 = 1_800;
/// Tokens per minute from which the catch is heavy: 90 a second.
pub const CATCH_HEAVY: u32 = 5_400;

/// The catch for an output speed: 0 none, 1 slow, 2 steady, 3 heavy.
#[must_use]
pub fn catch_level(tokens_per_min: u32) -> u8 {
    match tokens_per_min {
        t if t < CATCH_SLOW => 0,
        t if t < CATCH_STEADY => 1,
        t if t < CATCH_HEAVY => 2,
        _ => 3,
    }
}

/// Whether a session's ship is frozen over: it is stopped by a plan limit.
#[must_use]
pub fn frozen(s: &Session, _view: &FleetView) -> bool {
    matches!(s.activity, Activity::Limited { .. })
}

/// One effect as first seen: what identifies it and when ccworld first saw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Seen {
    /// Tells this occurrence from the next: the error's or freeze's `since_ms`, the
    /// compaction's `at_ms`.
    key: u64,
    /// When ccworld first saw it; `None` when it was there on the first look.
    at: Option<u64>,
}

/// The effects of one session as first seen.
#[derive(Clone, Copy, Debug, Default)]
struct Stamps {
    /// The error it burns for.
    error: Option<Seen>,
    /// The freeze it is held in.
    freeze: Option<Seen>,
    /// Its latest compaction.
    compaction: Option<Seen>,
}

/// Remembers, per live session, when each of its effects was first seen.
#[derive(Debug, Default)]
pub struct FxClock {
    /// Stamps by session id; only sessions of the last view.
    seen: BTreeMap<String, Stamps>,
    /// True once a view has been observed since the start or the last settle.
    started: bool,
}

impl FxClock {
    /// A clock that has seen nothing yet.
    #[must_use]
    pub fn new() -> FxClock {
        FxClock::default()
    }

    /// Has the next `observe` count every effect it has not seen as old: for a picture drawn
    /// again after nobody could see it. Effects seen before keep their age.
    pub fn settle(&mut self) {
        self.started = false;
    }

    /// Notes the effects of `view` at `t_ms` and forgets sessions not in it. On the first
    /// call, and the first after [`FxClock::settle`], every effect not yet seen counts as
    /// old.
    pub fn observe(&mut self, view: &FleetView, t_ms: u64) {
        let at = self.started.then_some(t_ms);
        self.seen
            .retain(|id, _| view.ships.iter().any(|s| &s.id == id));
        for s in &view.ships {
            let st = self.seen.entry(s.id.clone()).or_default();
            stamp(&mut st.error, error_key(s), at);
            stamp(&mut st.freeze, frozen(s, view).then(|| freeze_key(s)), at);
            stamp(&mut st.compaction, s.compaction.map(|c| c.at_ms), at);
        }
        self.started = true;
    }

    /// The effect record of `s` at `t_ms`. An effect not observed yet reads as old.
    #[must_use]
    pub fn ship_fx(&self, s: &Session, view: &FleetView, t_ms: u64) -> ShipFx {
        let st = self.seen.get(&s.id).copied().unwrap_or_default();
        ShipFx {
            error_ms: error_key(s).map(|k| age(st.error, k, t_ms).unwrap_or(OLD_MS)),
            frozen_ms: frozen(s, view)
                .then(|| age(st.freeze, freeze_key(s), t_ms).unwrap_or(OLD_MS)),
            cold: 0,
            catch: catch_level(s.tokens_per_min),
            subagents: s.subagents,
            compacted_ms: s.compaction.and_then(|c| age(st.compaction, c.at_ms, t_ms)),
            pre_lit: pre_lit(s),
            underway: false,
            crew: Crew::default(),
            corks: view.clashes.get(&s.id).map(|c| scrap::corks(c.tangle)),
        }
    }

    /// Sessions remembered: at most those of the last view.
    #[must_use]
    pub fn len(&self) -> usize {
        self.seen.len()
    }

    /// True when no session is remembered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }
}

/// Keeps `slot` while it still holds `key`, starts it afresh at `at` for a new key, and
/// clears it when the effect is gone.
fn stamp(slot: &mut Option<Seen>, key: Option<u64>, at: Option<u64>) {
    *slot = key.map(|key| match *slot {
        Some(seen) if seen.key == key => seen,
        _ => Seen { key, at },
    });
}

/// Milliseconds since `seen` was first seen, if it is `key` and was seen after the start.
fn age(seen: Option<Seen>, key: u64, t_ms: u64) -> Option<u64> {
    let at = seen.filter(|s| s.key == key)?.at?;
    Some(t_ms.saturating_sub(at))
}

/// What identifies the error a session burns for; `None` when it is not in error.
fn error_key(s: &Session) -> Option<u64> {
    match s.activity {
        Activity::Error { since_ms, .. } => Some(since_ms),
        _ => None,
    }
}

/// What identifies a freeze: when the limit was hit, 0 for a ship frozen without one.
fn freeze_key(s: &Session) -> u64 {
    match s.activity {
        Activity::Limited { since_ms, .. } => since_ms,
        _ => 0,
    }
}

/// Ports lit just before the latest compaction, out of 256; 256 when unknown.
fn pre_lit(s: &Session) -> u16 {
    let pre = s.compaction.and_then(|c| c.pre_tokens);
    let point = s.context.as_ref().and_then(|c| c.point_tokens);
    match (pre, point.filter(|p| *p > 0)) {
        (Some(pre), Some(point)) => {
            let lit = (u128::from(pre) * 256 / u128::from(point)).min(256);
            u16::try_from(lit).unwrap_or(256)
        }
        _ => 256,
    }
}
