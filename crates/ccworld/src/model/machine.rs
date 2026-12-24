//! The state machine: each session's `Activity`, from hook events or, without them, from its
//! transcript.
//!
//! Must not know: files, pixels, the terminal, the UI.

mod ended;
mod fallback;
mod hooks;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_clear;
#[cfg(test)]
mod tests_edges;
#[cfg(test)]
mod tests_ended;
#[cfg(test)]
mod tests_error;
#[cfg(test)]
mod tests_hold;
#[cfg(test)]
mod tests_interrupt;
#[cfg(test)]
mod tests_late;
#[cfg(test)]
mod tests_parallel;
#[cfg(test)]
mod tests_sign;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use self::ended::Ended;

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

/// One tool call as hook lines name it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Call {
    tool: Option<String>,
    detail: Option<String>,
    id: Option<String>,
}

impl Call {
    fn of(ev: &EventLine) -> Call {
        Call {
            tool: ev.tool.clone(),
            detail: ev.detail.clone(),
            id: ev.tool_use_id.clone(),
        }
    }

    /// Two lines name the same call when their ids agree or, when either has none, their tool
    /// and detail do. Parallel calls of one tool each get their own dialog.
    fn same(&self, other: &Call) -> bool {
        match (&self.id, &other.id) {
            (Some(a), Some(b)) => a == b,
            _ => self.tool == other.tool && self.detail == other.detail,
        }
    }
}

/// A prompt one call waits on, kept to recognise the event that resolves it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Block {
    agent: Agent,
    reason: BlockReason,
    since_ms: u64,
    call: Call,
}

impl Block {
    /// Decision 10: only the blocked call's own result counts, never a parallel sibling's. A
    /// block without a tool (from a notice) cannot be told apart, so any result answers it.
    fn resolved_by(&self, ev: &EventLine) -> bool {
        self.agent == ev.agent_id
            && self.since_ms <= ev.ts_ms
            && (self.call.tool.is_none() || self.call.same(&Call::of(ev)))
    }
}

/// Results remembered per agent; a turn's end forgets them all anyway.
const REMEMBERED_RESULTS: usize = 64;
/// How long a stopped subagent's end is kept, in event time. Hook lines land within a poll or
/// two of each other, so a minute is far beyond any late line.
const ENDED_KEPT_MS: u64 = 60_000;
/// Most agents whose answers are kept. A background task keeps every turn open, so without a
/// cap a day of subagents would pile up.
const MAX_ANSWERED: usize = 256;

/// What one agent has already had answered, to refuse a prompt line that lands after the
/// result of its own call. Hooks are separate processes, so a line can arrive a poll late.
#[derive(Clone, Debug, Default)]
struct Answers {
    /// The agent's turn ended here: any older prompt of it is over.
    ended_ms: Option<u64>,
    /// Calls that have a result, with the result's time, oldest first.
    results: VecDeque<(Call, u64)>,
}

impl Answers {
    /// Only the same call's result counts, so a parallel sibling's result never hides a
    /// prompt. A line without a tool (a notice) names no call, so any result covers it.
    fn covers(&self, ev: &EventLine) -> bool {
        if self.ended_ms.is_some_and(|t| ev.ts_ms < t) {
            return true;
        }
        let call = Call::of(ev);
        self.results.iter().any(|(c, t)| {
            let by_id = c.id.is_some() && call.id.is_some();
            (call.tool.is_none() || c.same(&call)) && (by_id || *t >= ev.ts_ms)
        })
    }

    fn add_result(&mut self, ev: &EventLine) {
        self.add_call(Call::of(ev), ev.ts_ms);
    }

    fn add_call(&mut self, call: Call, ts_ms: u64) {
        if self.results.len() == REMEMBERED_RESULTS {
            self.results.pop_front();
        }
        self.results.push_back((call, ts_ms));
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
    /// Open prompts, one per call. `activity` is `Blocked` while this is non-empty, and also
    /// for a `waiting` status read without hooks, the one block that has no entry here.
    blocks: Vec<Block>,
    /// Answered calls by agent, at most `MAX_ANSWERED` agents.
    answered: BTreeMap<Agent, Answers>,
    agents: BTreeSet<String>,
    doing: Option<String>,
    turn_start: Option<u64>,
    /// Time of a `Stop` not yet shown as `Done`, because the session file still said busy and
    /// the turn's own `Stop` hooks may send the agent back to work (decision 0197).
    held_stop_ms: Option<u64>,
    /// A turn that ended with background work running, until the main agent works again.
    ended: Option<Ended>,
    /// When the newest event that shows the main agent working came: its own tool result, a
    /// subagent it started or a compaction. A transcript error older than it is stale (R16).
    worked_ms: Option<u64>,
    saw_hooks: bool,
    /// Time of the newest `Interrupt` the hook rules took; work and prompt lines older than it
    /// are of the turn it ended.
    interrupted_ms: Option<u64>,
    last_event_ms: Option<u64>,
    /// The session's last sign of life: the newest of every hook event, `Interrupt` among
    /// them, and of the transcript lines.
    sign_ms: Option<u64>,
    plan_limit: Option<PlanLimit>,
    pending_rate_limit: Option<u64>,
    /// The pending rate limit came from a `StopFailure` hook, which (unlike a transcript
    /// error) ends the turn and so clears open prompts when its minute passes.
    rate_limit_hooked: bool,
    /// Newest status change time of the session file the no-hook rules have read; for an
    /// `Anchored` session a busy status no newer than this is a turn already accounted for.
    status_seen_ms: Option<u64>,
    /// Newest change time of a `waiting` status read from the session file, with hooks or
    /// without; a prompt is taken as approved only after this was seen.
    waiting_seen_ms: Option<u64>,
    /// Time of the newest API error the transcript rules have applied or found past; an error
    /// no newer is never applied again, since the transcript's facts come back every poll.
    error_handled_ms: Option<u64>,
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
            blocks: Vec::new(),
            answered: BTreeMap::new(),
            agents: BTreeSet::new(),
            doing: None,
            turn_start: None,
            held_stop_ms: None,
            ended: None,
            worked_ms: None,
            saw_hooks: false,
            interrupted_ms: None,
            last_event_ms: None,
            sign_ms: None,
            plan_limit: None,
            pending_rate_limit: None,
            rate_limit_hooked: false,
            status_seen_ms: None,
            waiting_seen_ms: None,
            error_handled_ms: None,
        }
    }

    /// Applies one poll's events in order and returns the transitions worth a notice:
    /// `Blocked` when the first prompt opens, `Errored` on entering an error.
    pub fn step(&mut self, s: &Step) -> Vec<Transition> {
        let mut out = Vec::new();
        let line = s.transcript.and_then(|f| f.last_line_ms);
        let event = s.events.iter().map(|e| e.ts_ms).max();
        self.sign_ms = self.sign_ms.max(line).max(event);
        let blocked_ms = match self.activity {
            Activity::Blocked { since_ms, .. } => Some(since_ms),
            _ => None,
        };
        for ev in s.events {
            hooks::apply(self, s.file, ev, &mut out);
        }
        fallback::apply(self, s, &mut out);
        if let Some(since_ms) = blocked_ms
            && self.activity == Activity::Working
        {
            self.answered_at(s, since_ms);
        }
        self.prune_answers();
        out
    }

    /// A session blocked since `since_ms` went back to work in this step, which is a sign of
    /// life: at the time of the event or transcript line that says so, else at the poll's, as
    /// when only the session file changed. A new tracker is never blocked before its first
    /// step, so replayed events keep their own times after a restart.
    fn answered_at(&mut self, s: &Step, since_ms: u64) {
        let event = s.events.iter().map(|e| e.ts_ms).max();
        let line = s.transcript.and_then(|f| f.last_unblock_ms);
        let told = event.max(line).filter(|at| *at >= since_ms);
        self.sign_ms = self.sign_ms.max(Some(told.unwrap_or(s.now_ms)));
    }

    /// The current activity.
    #[must_use]
    pub fn activity(&self) -> &Activity {
        &self.activity
    }

    /// The person looked at the session: `Done` becomes `Anchored` from `now_ms`, and a
    /// `Background` with no agent left is seen; any other state is left alone.
    pub fn visit(&mut self, now_ms: u64) {
        if matches!(self.activity, Activity::Done { .. }) {
            self.activity = Activity::Anchored { since_ms: now_ms };
        }
        self.see_ended();
    }

    /// After replaying old events on startup: a `Done` that began before `cutoff_ms` becomes
    /// `Anchored` from the time the turn ended, so old turns do not ask for attention again
    /// and the ship cap still sees how long each has been idle. A `Background` that old is
    /// seen.
    pub fn settle_replayed(&mut self, cutoff_ms: u64) {
        if let Activity::Done { since_ms } = self.activity
            && since_ms < cutoff_ms
        {
            self.activity = Activity::Anchored { since_ms };
        }
        if self.shown_ended().is_some_and(|e| e.since_ms < cutoff_ms) {
            self.see_ended();
        }
    }

    /// Subagents running now: those that said they started, or, after a turn that left more
    /// running, as many as its end named.
    #[must_use]
    pub fn subagents(&self) -> u32 {
        let named = self.ended.map_or(0, |e| e.agents);
        u32::try_from(self.agents.len())
            .unwrap_or(u32::MAX)
            .max(named)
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

    /// Time of the newest hook event seen, `Interrupt` apart, in milliseconds since the epoch.
    #[must_use]
    pub fn last_event_ms(&self) -> Option<u64> {
        self.last_event_ms
    }

    /// The session's last sign of life, in milliseconds since the epoch.
    #[must_use]
    pub fn sign_ms(&self) -> Option<u64> {
        self.sign_ms
    }

    /// Blocks on a `waiting` status read without hooks: the kind is unknown and no call is
    /// recorded, so only a later status clears it.
    fn enter_waiting(&mut self, since_ms: u64, out: &mut Vec<Transition>) {
        self.doing = None;
        self.activity = Activity::Blocked {
            reason: BlockReason::Waiting,
            since_ms,
        };
        out.push(Transition::Blocked {
            id: self.id.clone(),
            reason: BlockReason::Waiting,
            since_ms,
        });
    }

    /// Opens a prompt for the event's call; a second line for the same call (`PreToolUse`
    /// then `PermissionRequest`) only fills a missing id.
    fn enter_block(&mut self, reason: BlockReason, ev: &EventLine, out: &mut Vec<Transition>) {
        if self
            .answered
            .get(&ev.agent_id)
            .is_some_and(|a| a.covers(ev))
        {
            return;
        }
        self.held_stop_ms = None;
        if ev.agent_id.is_none() {
            self.ended = None;
        }
        // A waiting block already notified, so a prompt that arrives late does not repeat it.
        let first = !matches!(self.activity, Activity::Blocked { .. });
        let call = Call::of(ev);
        match self
            .blocks
            .iter_mut()
            .find(|b| b.agent == ev.agent_id && b.call.same(&call))
        {
            Some(b) => {
                if b.call.id.is_none() {
                    b.call.id = call.id;
                }
            }
            None => self.blocks.push(Block {
                agent: ev.agent_id.clone(),
                reason,
                since_ms: ev.ts_ms,
                call,
            }),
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
        if let Some(b) = self.blocks.iter().min_by_key(|b| b.since_ms) {
            self.doing = blocked_doing(&b.reason, b.call.detail.as_deref());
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
            .retain(|b| b.since_ms > ts_ms || !pick(&b.agent));
    }

    /// Moves to `next` once no prompt is open; while one is, stays `Blocked` on the earliest.
    /// `Working` is an ended turn's `Background` while the main agent has not worked since.
    /// Returns whether the move happened.
    fn settle(&mut self, next: Activity, out: &mut Vec<Transition>) -> bool {
        if !self.blocks.is_empty() {
            self.show_blocks();
            return false;
        }
        // Whatever moves the session, work going on included, leaves a held `Stop` behind.
        self.held_stop_ms = None;
        let next = match self.ended {
            Some(ended) if next == Activity::Working => ended.activity(),
            _ => {
                if next != Activity::Working {
                    self.ended = None;
                }
                next
            }
        };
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

    fn has_block(&self, agent: &Agent) -> bool {
        self.blocks.iter().any(|b| &b.agent == agent)
    }

    /// Forgets subagents that stopped over a minute of event time ago, then the oldest ones
    /// past `MAX_ANSWERED`. The main agent's entry is one and stays.
    fn prune_answers(&mut self) {
        let newest = self.last_event_ms.unwrap_or(0);
        self.answered.retain(|agent, a| {
            agent.is_none()
                || a.ended_ms
                    .is_none_or(|t| t.saturating_add(ENDED_KEPT_MS) >= newest)
        });
        while self.answered.len() > MAX_ANSWERED {
            let oldest = (self.answered.iter())
                .filter(|(agent, _)| agent.is_some())
                .min_by_key(|(_, a)| a.ended_ms.unwrap_or(u64::MAX))
                .map(|(agent, _)| agent.clone());
            let Some(agent) = oldest else { break };
            self.answered.remove(&agent);
        }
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
        BlockReason::Waiting => None,
    }
}
