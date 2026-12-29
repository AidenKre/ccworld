//! What a tick tells the debug log: the sessions that came, went or changed state in a poll,
//! the poll itself, and a frame that took too long with the time of each of its phases.
//!
//! Only names, ids shortened and numbers are written: no working directory, no session name,
//! no text an event or a transcript carried.
//!
//! Must not know: file formats, escape bytes, how the log is written.

use std::collections::BTreeMap;
use std::time::Instant;

use crate::debug::redact::short_id;
use crate::debug::{self, Level, Value, field};
use crate::events::name::HookEvent;
use crate::model::fleet::Fleet;
use crate::model::types::{Activity, Snapshot};

/// A tick taking longer than this many microseconds is written to the log: a tick comes every
/// 200 ms, and a quiet one takes a small part of 10 ms.
pub(super) const OVERRUN_US: u64 = 10_000;

/// The name of what a session is doing, for the log.
pub(super) fn activity_name(activity: &Activity) -> &'static str {
    match activity {
        Activity::Working => "working",
        Activity::Blocked { .. } => "blocked",
        Activity::Done { .. } => "done",
        Activity::Background { .. } => "background",
        Activity::Anchored { .. } => "anchored",
        Activity::Limited { .. } => "limited",
        Activity::CutOff { .. } => "cut_off",
        Activity::Error { .. } => "error",
    }
}

/// What each live session is doing, by id.
pub(super) type States = BTreeMap<String, &'static str>;

/// What each live session of `fleet` is doing at `now_ms`.
pub(super) fn states(fleet: &Fleet, now_ms: u64) -> States {
    fleet
        .view(now_ms)
        .ships
        .iter()
        .map(|s| (s.id.clone(), activity_name(&s.activity)))
        .collect()
}

/// Why `id` is no longer live, from what the poll found.
fn removal_reason(id: &str, snap: &Snapshot, restarted: &[(String, String)]) -> &'static str {
    if restarted.iter().any(|(old, _)| old == id) {
        "restarted"
    } else if snap
        .events
        .iter()
        .any(|e| e.session_id == id && e.event == HookEvent::SessionEnd)
    {
        "session_end"
    } else if snap.dead.contains(id) {
        "process_gone"
    } else {
        "file_gone"
    }
}

/// The hook event that last touched `id` in this poll, or `session file` when none did.
fn change_reason<'a>(id: &str, snap: &'a Snapshot) -> &'a str {
    snap.events
        .iter()
        .rev()
        .find(|e| e.session_id == id)
        .map_or("session file", |e| e.event.name())
}

/// Writes one line for each session that appeared, went or changed what it is doing between
/// `before` and `after`. `restarted` holds the (old id, new id) pairs the poll found.
pub(super) fn report(
    before: &States,
    after: &States,
    snap: &Snapshot,
    restarted: &[(String, String)],
) {
    for (id, now) in after {
        match before.get(id) {
            None => {
                let reason = if restarted.iter().any(|(_, new)| new == id) {
                    "restarted"
                } else {
                    "found"
                };
                log("added", || {
                    vec![
                        field("id", short_id(id)),
                        field("state", *now),
                        field("reason", reason),
                    ]
                });
            }
            Some(was) if was != now => log("state", || {
                vec![
                    field("id", short_id(id)),
                    field("from", *was),
                    field("to", *now),
                    field("reason", change_reason(id, snap)),
                ]
            }),
            Some(_) => {}
        }
    }
    for (id, was) in before.iter().filter(|(id, _)| !after.contains_key(*id)) {
        log("removed", || {
            vec![
                field("id", short_id(id)),
                field("from", *was),
                field("reason", removal_reason(id, snap, restarted)),
            ]
        });
    }
}

/// Writes a `sessions` event at info.
fn log(event: &str, fields: impl FnOnce() -> Vec<(String, Value)>) {
    debug::log(Level::Info, "sessions", event, fields);
}

/// Writes what a poll found, for the trace level.
pub(super) fn log_poll(snap: &Snapshot) {
    debug::log(Level::Trace, "sessions", "poll", || {
        vec![
            field("sessions", (snap.sessions.len() + snap.dead.len()) as u64),
            field("alive", snap.sessions.len() as u64),
            field("events", snap.events.len() as u64),
            field("transcripts", snap.transcripts.len() as u64),
        ]
    });
}

/// The parts of a tick that are timed, in the order they run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    /// Polling the sources and advancing the fleet, up to the focus check.
    Poll,
    /// Sending the notices and gathering what the frame will say.
    Notify,
    /// Composing the frame.
    Compose,
    /// Diffing the frame and handing it to the thread that writes it; the write is not timed.
    Present,
}

/// How long each phase of one tick took, in microseconds; nothing is read from the clock
/// unless the log wants frame overruns.
pub(super) struct FrameTimer {
    /// When the phase now running began; `None` when the log does not want the timing.
    since: Option<Instant>,
    /// The time of each phase, indexed by [`Phase`].
    micros: [u64; 4],
}

impl FrameTimer {
    /// Starts timing a tick, or does nothing when no log wants it.
    #[cfg(test)]
    pub(super) fn start() -> FrameTimer {
        FrameTimer::start_for(false)
    }

    /// Starts timing a tick when the profiler is on (`profiling`) or a log wants it.
    pub(super) fn start_for(profiling: bool) -> FrameTimer {
        FrameTimer {
            since: (profiling || debug::enabled(Level::Debug)).then(Instant::now),
            micros: [0; 4],
        }
    }

    /// The time of each phase in microseconds, in the order of [`Phase`]; all zero when the
    /// timer was not started.
    pub(super) fn phases(&self) -> [u64; 4] {
        self.micros
    }

    /// Ends `phase` here, and begins the next.
    pub(super) fn end(&mut self, phase: Phase) {
        if let Some(since) = self.since {
            let now = Instant::now();
            let spent = now.duration_since(since).as_micros();
            self.micros[phase as usize] = u64::try_from(spent).unwrap_or(u64::MAX);
            self.since = Some(now);
        }
    }

    /// Writes the overrun line if the tick took more than [`OVERRUN_US`].
    pub(super) fn finish(&self) {
        if self.since.is_some() && debug::enabled(Level::Debug) && over(self.total()) {
            debug::log(Level::Debug, "app", "frame_overrun", || self.fields());
        }
    }

    /// The time of the whole tick.
    fn total(&self) -> u64 {
        self.micros.iter().fold(0, |sum, m| sum.saturating_add(*m))
    }

    /// The overrun line's fields: the total and each phase.
    fn fields(&self) -> Vec<(String, Value)> {
        let phase = |name, p: Phase| field(name, self.micros[p as usize]);
        vec![
            field("total_us", self.total()),
            phase("poll_us", Phase::Poll),
            phase("notify_us", Phase::Notify),
            phase("compose_us", Phase::Compose),
            phase("present_us", Phase::Present),
        ]
    }
}

/// Whether a tick of `total_us` microseconds is an overrun: strictly over [`OVERRUN_US`].
fn over(total_us: u64) -> bool {
    total_us > OVERRUN_US
}

#[cfg(test)]
mod tests;
