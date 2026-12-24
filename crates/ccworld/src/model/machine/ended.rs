//! A turn that ended while background work still ran (decision 0198): what was left running,
//! and what the session shows until the main agent works again.
//!
//! Must not know: files, pixels, the terminal, the UI.

use super::Tracker;
use crate::model::types::{Activity, Transition};

/// The ended turn of a session whose background work runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ended {
    /// When the turn ended.
    pub(super) since_ms: u64,
    /// Background agents running then.
    pub(super) agents: u32,
    /// Other background tasks running then: shells, monitors, servers.
    pub(super) tasks: u32,
    /// The person has looked at the session since.
    pub(super) seen: bool,
}

impl Ended {
    /// What the session shows while nothing else holds it.
    pub(super) fn activity(self) -> Activity {
        Activity::Background {
            since_ms: self.since_ms,
            agents: self.agents,
            tasks: self.tasks,
            seen: self.seen,
        }
    }
}

impl Tracker {
    /// The ended turn, while it is what the session shows.
    pub(super) fn shown_ended(&self) -> Option<Ended> {
        self.ended
            .filter(|_| matches!(self.activity, Activity::Background { .. }))
    }

    /// The main agent works again: the ended turn is past.
    pub(super) fn wake(&mut self, out: &mut Vec<Transition>) {
        let shown = self.shown_ended().is_some();
        self.ended = None;
        if shown {
            self.settle(Activity::Working, out);
        }
    }

    /// Marks an ended turn with no agent left as looked at.
    pub(super) fn see_ended(&mut self) {
        if let Some(mut ended) = self.shown_ended()
            && ended.agents == 0
        {
            ended.seen = true;
            self.ended = Some(ended);
            self.activity = ended.activity();
        }
    }
}
