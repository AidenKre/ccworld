//! Which session processes are alive: when the probe is asked, and what its answer changes.
//!
//! Must not know: how a probe finds a process.

use super::{LIVENESS_MS_PROC, LIVENESS_MS_PS, PROBE_FAILURE_LIMIT, Sources, due};
use crate::app::marks::{Job, mark};
use crate::procs::alive;
use std::collections::BTreeMap;

/// A probe asked and not yet answered: `None` while it still runs, then once what
/// [`Probe`](super::Probe) would have returned. Dropping it ends whatever it started.
pub type Pending = Box<dyn FnMut() -> Option<Option<BTreeMap<u32, u64>>>>;

/// Starts a probe of `(pids, now_s)` without waiting for it.
pub type Ask = Box<dyn FnMut(&[u32], u64) -> Pending>;

impl Sources {
    /// From now on the periodic liveness probes are started through `ask` and their answers
    /// taken by a later poll, so no poll waits for them. A probe forced by a new session or an
    /// ended one is still waited for: that poll's answer must show it.
    pub fn ask_aside(&mut self, ask: Ask) {
        self.ask = Some(ask);
    }

    /// Takes the answer of an earlier probe if it has come, and asks which session processes
    /// exist when it is time or `force` is set.
    pub(super) fn probe_liveness(&mut self, now_ms: u64, force: bool) {
        let every = if self.cheap_probe {
            LIVENESS_MS_PROC
        } else {
            LIVENESS_MS_PS
        };
        let due = force || due(self.probe_at, now_ms, every);
        if !due && self.pending.is_none() {
            return;
        }
        let _mark = mark(self.marks.as_ref(), Job::Liveness);
        if force {
            // Its answer would be older than this one and know nothing of a new session.
            self.pending = None;
        } else if let Some(answer) = self.pending.as_mut().and_then(|pending| pending()) {
            self.pending = None;
            self.take_starts(answer);
        }
        if !due {
            return;
        }
        self.probe_at = Some(now_ms);
        let pids: Vec<u32> = self.files.iter().map(|f| f.pid).collect();
        if let Some(ask) = self.ask.as_mut().filter(|_| !force) {
            self.pending = Some(ask(&pids, now_ms / 1000));
        } else {
            let answer = (self.probe)(&pids, now_ms / 1000);
            self.take_starts(answer);
        }
    }

    /// What a probe's answer changes.
    fn take_starts(&mut self, starts: Option<BTreeMap<u32, u64>>) {
        // A probe that could not run says nothing about any pid, so the last answer stands
        // for a few tries; past the limit nothing is known and no session is shown.
        let Some(starts) = starts else {
            self.probe_failures = self.probe_failures.saturating_add(1);
            if self.probe_failures >= PROBE_FAILURE_LIMIT {
                self.alive.clear();
            }
            return;
        };
        self.probe_failures = 0;
        let wanted: Vec<(u32, Option<u64>)> = self
            .files
            .iter()
            .map(|f| (f.pid, f.started_at_ms.map(|ms| ms / 1000)))
            .collect();
        self.alive = alive(&wanted, &starts);
        self.starts = starts;
    }
}
