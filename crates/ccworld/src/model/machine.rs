//! The state machine: each session's `Activity`, from hook events or, without them, from its
//! transcript.
//!
//! Must not know: files, pixels, the terminal, the UI.

mod fallback;
mod hooks;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_parallel;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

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

/// Key of the per-agent maps: the subagent id, `None` for the main agent.
type Agent = Option<String>;

/// A prompt one agent waits on, kept to recognise the event that resolves it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Block {
    reason: BlockReason,
    since_ms: u64,
    tool: Option<String>,
    detail: Option<String>,
    tool_use_id: Option<String>,
}

impl Block {
    /// Decision 10: only the blocked call's own result counts, never a parallel sibling's. A
    /// block without a tool (from a notice) cannot be told apart, so any result answers it.
    fn resolved_by(&self, ev: &EventLine) -> bool {
        match &self.tool_use_id {
            Some(id) => ev.tool_use_id.as_ref() == Some(id),
            None => self.tool.is_none() || (self.tool == ev.tool && self.detail == ev.detail),
        }
    }
}

/// Tool call ids remembered per agent; a turn's end forgets them all anyway.
const REMEMBERED_IDS: usize = 64;

/// What one agent has already had answered, to refuse a prompt line that lands after the
/// result of its own call. Hooks are separate processes, so a line can arrive a poll late.
#[derive(Clone, Debug, Default)]
struct Answers {
    /// The agent's turn ended here: any older prompt of it is over.
    ended_ms: Option<u64>,
    /// Newest result time by tool name.
    by_tool: BTreeMap<String, u64>,
    /// Ids of calls that have a result, oldest first.
    ids: VecDeque<String>,
}

impl Answers {
    /// Only the same call's result counts, so a parallel sibling's result never hides a
    /// prompt. A line without a tool (a notice) names no call, so any result covers it.
    fn covers(&self, ev: &EventLine) -> bool {
        if self.ended_ms.is_some_and(|t| ev.ts_ms < t) {
            return true;
        }
        match (&ev.tool_use_id, &ev.tool) {
            (Some(id), _) => self.ids.contains(id),
            (None, Some(tool)) => self.by_tool.get(tool).is_some_and(|t| *t >= ev.ts_ms),
            (None, None) => self.by_tool.values().any(|t| *t >= ev.ts_ms),
        }
    }

    fn add_result(&mut self, ev: &EventLine) {
        if let Some(tool) = &ev.tool {
            let t = self.by_tool.entry(tool.clone()).or_insert(ev.ts_ms);
            *t = (*t).max(ev.ts_ms);
        }
        if let Some(id) = &ev.tool_use_id {
            if self.ids.len() == REMEMBERED_IDS {
                self.ids.pop_front();
            }
            self.ids.push_back(id.clone());
        }
    }

    fn end(&mut self, ts_ms: u64) {
        self.ended_ms = Some(self.ended_ms.map_or(ts_ms, |t| t.max(ts_ms)));
    }
}

/// One session's state, advanced by `step` and by the person looking at it.
#[derive(Clone, Debug)]
pub struct Tracker {
    id: String,
    activity: Activity,
    /// Open prompts by agent; `activity` is `Blocked` exactly while this is non-empty.
    blocks: BTreeMap<Agent, Block>,
    /// Answered calls by agent. Subagent entries last until the turn ends, so this is bounded
    /// by one turn's agents.
    answered: BTreeMap<Agent, Answers>,
    agents: BTreeSet<String>,
    doing: Option<String>,
    turn_start: Option<u64>,
    saw_hooks: bool,
    last_event_ms: Option<u64>,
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
            blocks: BTreeMap::new(),
            answered: BTreeMap::new(),
            agents: BTreeSet::new(),
            doing: None,
            turn_start: None,
            saw_hooks: false,
            last_event_ms: None,
            plan_limit: None,
            pending_rate_limit: None,
        }
    }

    /// Applies one poll's events in order and returns the transitions worth a notice:
    /// `Blocked` when the first prompt opens, `Errored` on entering an error.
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

    /// True once any hook event has arrived for this session.
    #[must_use]
    pub fn saw_hooks(&self) -> bool {
        self.saw_hooks
    }

    /// Time of the newest hook event seen, in milliseconds since the epoch.
    #[must_use]
    pub fn last_event_ms(&self) -> Option<u64> {
        self.last_event_ms
    }

    /// Opens a prompt for the event's agent. An agent asks one thing at a time, so a prompt
    /// for another tool replaces its open one; the same tool only fills a missing id.
    fn enter_block(&mut self, reason: BlockReason, ev: &EventLine, out: &mut Vec<Transition>) {
        if self
            .answered
            .get(&ev.agent_id)
            .is_some_and(|a| a.covers(ev))
        {
            return;
        }
        let first = self.blocks.is_empty();
        match self.blocks.get_mut(&ev.agent_id) {
            Some(b) if b.tool == ev.tool => {
                if b.tool_use_id.is_none() {
                    b.tool_use_id.clone_from(&ev.tool_use_id);
                }
            }
            _ => {
                let block = Block {
                    reason,
                    since_ms: ev.ts_ms,
                    tool: ev.tool.clone(),
                    detail: ev.detail.clone(),
                    tool_use_id: ev.tool_use_id.clone(),
                };
                self.blocks.insert(ev.agent_id.clone(), block);
            }
        }
        self.show_blocks();
        if let (true, Activity::Blocked { reason, since_ms }) = (first, &self.activity) {
            out.push(Transition::Blocked {
                id: self.id.clone(),
                reason: reason.clone(),
                since_ms: *since_ms,
            });
        }
    }

    /// Shows the earliest open prompt, which the person has waited on longest.
    fn show_blocks(&mut self) {
        if let Some(b) = self.blocks.values().min_by_key(|b| b.since_ms) {
            self.doing = blocked_doing(&b.reason, b.detail.as_deref());
            self.activity = Activity::Blocked {
                reason: b.reason.clone(),
                since_ms: b.since_ms,
            };
        }
    }

    /// Closes the prompts of the agents `pick` selects, except those opened after `ts_ms`:
    /// a stale event is no evidence that a newer prompt resolved.
    fn close_blocks(&mut self, ts_ms: u64, pick: impl Fn(&Agent) -> bool) {
        self.blocks
            .retain(|agent, b| b.since_ms > ts_ms || !pick(agent));
    }

    /// Moves to `next` once no prompt is open; while one is, stays `Blocked` on the earliest.
    /// Returns whether the move happened.
    fn settle(&mut self, next: Activity, out: &mut Vec<Transition>) -> bool {
        if !self.blocks.is_empty() {
            self.show_blocks();
            return false;
        }
        if matches!(self.activity, Activity::Blocked { .. }) || next != Activity::Working {
            self.doing = None;
        }
        if next != Activity::Working {
            self.turn_start = None;
        }
        if let Activity::Error { message, since_ms } = &next
            && !matches!(self.activity, Activity::Error { .. })
        {
            out.push(Transition::Errored {
                id: self.id.clone(),
                message: message.clone(),
                since_ms: *since_ms,
            });
        }
        self.activity = next;
        true
    }

    fn answers(&mut self, agent: &Agent) -> &mut Answers {
        self.answered.entry(agent.clone()).or_default()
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
