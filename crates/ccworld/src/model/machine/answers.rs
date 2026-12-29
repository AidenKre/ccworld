//! What one agent has already had answered, so that a prompt line which lands late does not
//! open again.
//!
//! Must not know: files, pixels, the terminal, the UI.

use std::collections::VecDeque;

use super::Call;
use crate::events::EventLine;

/// Results remembered per agent; a turn's end forgets them all anyway.
const REMEMBERED_RESULTS: usize = 64;

/// What one agent has already had answered, to refuse a prompt line that lands after the
/// result of its own call. Hooks are separate processes, so a line can arrive a poll late.
#[derive(Clone, Debug, Default)]
pub(super) struct Answers {
    /// The agent's turn ended here: any older prompt of it is over.
    pub(super) ended_ms: Option<u64>,
    /// Calls that have a result, with the result's time, oldest first.
    pub(super) results: VecDeque<(Call, u64)>,
}

impl Answers {
    /// Only the same call's result counts, so a parallel sibling's result never hides a
    /// prompt. A line without a tool (a notice) names no call, so any result covers it.
    pub(super) fn covers(&self, ev: &EventLine) -> bool {
        if self.ended_ms.is_some_and(|t| ev.ts_ms < t) {
            return true;
        }
        let call = Call::of(ev);
        self.results.iter().any(|(c, t)| {
            let by_id = c.id.is_some() && call.id.is_some();
            (call.tool.is_none() || c.same(&call)) && (by_id || *t >= ev.ts_ms)
        })
    }

    pub(super) fn add_result(&mut self, ev: &EventLine) {
        self.add_call(Call::of(ev), ev.ts_ms);
    }

    pub(super) fn add_call(&mut self, call: Call, ts_ms: u64) {
        if self.results.len() == REMEMBERED_RESULTS {
            self.results.pop_front();
        }
        self.results.push_back((call, ts_ms));
    }

    pub(super) fn end(&mut self, ts_ms: u64) {
        self.ended_ms = Some(self.ended_ms.map_or(ts_ms, |t| t.max(ts_ms)));
    }
}
