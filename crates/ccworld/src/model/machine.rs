//! The state machine: each session's `Activity`, from hook events or, without them, from its
//! transcript.
//!
//! Must not know: files, pixels, the terminal, the UI.

mod fallback;
mod hooks;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use crate::claude::sessions::{SessionFile, SessionStatus};
use crate::claude::transcript::TranscriptFacts;
use crate::events::EventLine;
use crate::model::types::{Activity, BlockReason, PlanLimit, Transition};

/// One poll's input for one session.
pub struct Step<'a> {
    /// Poll time in milliseconds since the epoch.
    pub now_ms: u64,
    /// The session's file as read this poll.
    pub file: &'a SessionFile,
    /// This session's new events, in (ts, seq) order.
    pub events: &'a [EventLine],
    /// The transcript's facts, when they changed this poll.
    pub transcript: Option<&'a TranscriptFacts>,
}

/// The prompt a blocked session waits on, kept to recognise the event that resolves it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Block {
    agent: Option<String>,
    tool: Option<String>,
    detail: Option<String>,
    tool_use_id: Option<String>,
}

impl Block {
    fn of(ev: &EventLine) -> Block {
        Block {
            agent: ev.agent_id.clone(),
            tool: ev.tool.clone(),
            detail: ev.detail.clone(),
            tool_use_id: ev.tool_use_id.clone(),
        }
    }

    /// Decision 10: only the blocked call's own result counts, never a parallel sibling's.
    fn resolved_by(&self, ev: &EventLine) -> bool {
        if self.agent != ev.agent_id {
            return false;
        }
        match &self.tool_use_id {
            Some(id) => ev.tool_use_id.as_ref() == Some(id),
            None => self.tool == ev.tool && self.detail == ev.detail,
        }
    }
}

/// One session's state, advanced by `step` and by the person looking at it.
#[derive(Clone, Debug)]
pub struct Tracker {
    id: String,
    activity: Activity,
    /// `Some` exactly while `activity` is `Blocked`.
    block: Option<Block>,
    agents: BTreeSet<String>,
    doing: Option<String>,
    turn_start: Option<u64>,
    saw_hooks: bool,
    plan_limit: Option<PlanLimit>,
    pending_rate_limit: Option<u64>,
}

impl Tracker {
    /// A tracker for a newly seen session: `Working` when its file says busy, else
    /// `Anchored` from `now_ms`.
    #[must_use]
    pub fn new(file: &SessionFile, now_ms: u64) -> Tracker {
        let activity = if file.status == Some(SessionStatus::Busy) {
            Activity::Working
        } else {
            Activity::Anchored { since_ms: now_ms }
        };
        Tracker {
            id: file.session_id.clone(),
            activity,
            block: None,
            agents: BTreeSet::new(),
            doing: None,
            turn_start: None,
            saw_hooks: false,
            plan_limit: None,
            pending_rate_limit: None,
        }
    }

    /// Applies one poll's events in order and returns the transitions worth a notice:
    /// `Blocked` on entering a block from any other state, `Errored` on entering an error.
    pub fn step(&mut self, s: &Step) -> Vec<Transition> {
        let mut out = Vec::new();
        for ev in s.events {
            hooks::apply(self, ev, &mut out);
        }
        out
    }

    /// The current activity.
    #[must_use]
    pub fn activity(&self) -> &Activity {
        &self.activity
    }

    /// The person looked at the session: `Done` becomes `Anchored` from `now_ms`; any other
    /// state is left alone.
    pub fn visit(&mut self, now_ms: u64) {
        if matches!(self.activity, Activity::Done { .. }) {
            self.activity = Activity::Anchored { since_ms: now_ms };
        }
    }

    /// After replaying old events on startup: a `Done` that began before `cutoff_ms` becomes
    /// `Anchored` from `now_ms`, so old turns do not ask for attention again.
    pub fn settle_replayed(&mut self, cutoff_ms: u64, now_ms: u64) {
        if matches!(self.activity, Activity::Done { since_ms } if since_ms < cutoff_ms) {
            self.activity = Activity::Anchored { since_ms: now_ms };
        }
    }

    /// Subagents running now.
    #[must_use]
    pub fn subagents(&self) -> u32 {
        u32::try_from(self.agents.len()).unwrap_or(u32::MAX)
    }

    /// Short text of what the session does or waits on.
    #[must_use]
    pub fn doing(&self) -> Option<&str> {
        self.doing.as_deref()
    }

    /// Start of the running turn in milliseconds; `None` once it has ended.
    #[must_use]
    pub fn turn_started_ms(&self) -> Option<u64> {
        self.turn_start
    }

    /// The plan limit this session hit, while it holds.
    #[must_use]
    pub fn plan_limit(&self) -> Option<&PlanLimit> {
        self.plan_limit.as_ref()
    }

    /// When a turn failed on a rate limit that the transcript rules have yet to classify.
    #[must_use]
    pub fn pending_rate_limit(&self) -> Option<u64> {
        self.pending_rate_limit
    }

    /// True once any hook event has arrived for this session.
    #[must_use]
    pub fn saw_hooks(&self) -> bool {
        self.saw_hooks
    }

    fn is_blocked(&self) -> bool {
        self.block.is_some()
    }

    /// Enters `Blocked`. While already blocked the first `since` stands and no new
    /// transition is made: the person was told once.
    fn enter_block(&mut self, reason: BlockReason, ev: &EventLine, out: &mut Vec<Transition>) {
        if let (Activity::Blocked { reason: cur, .. }, Some(block)) =
            (&mut self.activity, &mut self.block)
        {
            if *cur == reason {
                if block.tool_use_id.is_none() {
                    block.tool_use_id.clone_from(&ev.tool_use_id);
                }
            } else {
                self.doing = blocked_doing(&reason, ev.detail.as_deref());
                *cur = reason;
                *block = Block::of(ev);
            }
            return;
        }
        self.doing = blocked_doing(&reason, ev.detail.as_deref());
        self.block = Some(Block::of(ev));
        self.activity = Activity::Blocked {
            reason: reason.clone(),
            since_ms: ev.ts_ms,
        };
        out.push(Transition::Blocked {
            id: self.id.clone(),
            reason,
            since_ms: ev.ts_ms,
        });
    }

    /// Moves to a state other than `Blocked`, unless a block began after `ts_ms`: a stale
    /// event is no evidence that the prompt resolved. Returns whether the move happened.
    fn leave(&mut self, next: Activity, ts_ms: u64, out: &mut Vec<Transition>) -> bool {
        if matches!(self.activity, Activity::Blocked { since_ms, .. } if ts_ms < since_ms) {
            return false;
        }
        if self.block.take().is_some() || next != Activity::Working {
            self.doing = None;
        }
        if next != Activity::Working {
            self.turn_start = None;
        }
        if let Activity::Error { message, since_ms } = &next {
            out.push(Transition::Errored {
                id: self.id.clone(),
                message: message.clone(),
                since_ms: *since_ms,
            });
        }
        self.activity = next;
        true
    }
}

/// `"<tool>: <detail>"` for a permission, the detail alone for a question or a plan.
fn blocked_doing(reason: &BlockReason, detail: Option<&str>) -> Option<String> {
    match reason {
        BlockReason::Permission { tool } => Some(match detail {
            Some(d) => format!("{tool}: {d}"),
            None => tool.clone(),
        }),
        BlockReason::Question | BlockReason::Plan => detail.map(str::to_owned),
    }
}
