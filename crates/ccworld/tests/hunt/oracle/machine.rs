//! One session's state as the spec gives it (R12 to R15): its open prompts, which events and
//! transcript lines resolve them, the turn's end, the plan limit, and the two clocks that move
//! a session without an event (the idle fallback and a rate limit's minute). It is written
//! from the spec lines, not from the app's code, so that the screen is held to the spec.
//!
//! Must not know: files, the app, the screen or which step an event came from.

use crate::payload::LIMIT_RESETS_S;
use crate::rules::State;

/// How long a rate limit without a plan quota waits for a newer line before it is an error
/// (R14).
const RATE_SILENCE_MS: u64 = 60_000;
/// How long after a transcript line is written the app has surely read it: the files are
/// scanned once a second.
const READ_LAG_MS: u64 = 1_400;
/// How long a working session whose file says idle waits before it is anchored (R15).
const IDLE_FALLBACK_MS: u64 = 5_000;

/// Who an event is about: the main agent, or the one subagent the run has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Agent {
    /// No `agent_id`.
    Main,
    /// `agent_id` `a1`.
    Sub,
}

/// The tools a prompt or its answer names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tool {
    /// A shell command.
    Bash,
    /// `AskUserQuestion`.
    Ask,
    /// `ExitPlanMode`.
    Plan,
}

/// One tool call as an event line names it: the tool, what it does (the line's detail), and
/// its `tool_use_id` when it has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Call {
    /// The tool; none for a notice.
    pub(crate) tool: Option<Tool>,
    /// Which input the call has, standing for the detail text.
    pub(crate) detail: u8,
    /// The `tool_use_id`, as a number.
    pub(crate) id: Option<u32>,
}

impl Call {
    /// Two lines name one call when their ids agree or, when either has none, their tool and
    /// detail do (R12).
    fn same(self, other: Call) -> bool {
        match (self.id, other.id) {
            (Some(a), Some(b)) => a == b,
            _ => self.tool == other.tool && self.detail == other.detail,
        }
    }
}

/// What a `SessionStart` says it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// A new session.
    Startup,
    /// `resume` or `clear`: a fresh, idle session.
    Fresh,
    /// A compaction: work in progress.
    Compact,
}

/// The kinds of hook event the state follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// `PermissionRequest` or a prompting `PreToolUse`.
    Block(Call),
    /// `Notification` `permission_prompt`.
    Notice,
    /// `PostToolUse` or `PostToolUseFailure`.
    Post(Call),
    /// `UserPromptSubmit`.
    Prompt,
    /// `SubagentStart`.
    SubStart,
    /// `SubagentStop`.
    SubStop,
    /// `PreCompact`.
    Compact,
    /// `SessionStart`.
    Start(Source),
    /// `Stop`; true when background tasks run.
    Stop(bool),
    /// `StopFailure` with a server error.
    Fail,
    /// `StopFailure` with `rate_limit`.
    FailRate,
    /// `Notification` `idle_prompt`.
    Idle,
    /// An event that changes nothing (`SessionEnd`).
    Nop,
}

/// A hook event with the time it is stamped.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Event {
    /// When the hook ran, in milliseconds.
    pub(crate) ts: u64,
    /// Whose it is.
    pub(crate) agent: Agent,
    /// What it says.
    pub(crate) kind: Kind,
}

/// A prompt open on one call.
#[derive(Clone, Copy, Debug)]
struct Block {
    agent: Agent,
    since: u64,
    call: Call,
}

/// What one agent has had answered: where its turn ended, and the calls with a result.
#[derive(Clone, Debug, Default)]
struct Answers {
    ended: Option<u64>,
    results: Vec<(Call, u64)>,
}

impl Answers {
    /// Whether a prompt line stamped `ts` for `call` is already answered (it landed late).
    fn covers(&self, call: Call, ts: u64) -> bool {
        if self.ended.is_some_and(|e| ts < e) {
            return true;
        }
        self.results.iter().any(|(c, t)| {
            let by_id = c.id.is_some() && call.id.is_some();
            (call.tool.is_none() || c.same(call)) && (by_id || *t >= ts)
        })
    }
}

/// One session's state.
#[derive(Clone, Debug)]
pub(crate) struct Machine {
    /// What the session is doing.
    pub(crate) state: State,
    blocks: Vec<Block>,
    answered: [Answers; 2],
    /// A rate limit's time, while it waits for its minute.
    pending_rate: Option<u64>,
    /// When a transcript line that ends the wait will have been read, and whether an event
    /// landed meanwhile that its outcome depends on.
    clear_at: Option<u64>,
    raced: bool,
    /// Time of the newest hook event, and of the newest busy status written.
    newest: u64,
    last_event: Option<u64>,
    /// When the session file was last written as idle by a step, if it still says so.
    idle_since: Option<u64>,
    /// When the plan limit lifts, while the session is held by it, when its line was written,
    /// and whether one was met.
    limit_until: Option<u64>,
    limit_at: u64,
    limit_met: bool,
}

/// The index of an agent in the per-agent tables.
fn at(agent: Agent) -> usize {
    usize::from(agent == Agent::Sub)
}

impl Machine {
    /// A session that has just appeared, idle.
    pub(crate) fn fresh() -> Machine {
        Machine {
            state: State::Idle,
            blocks: Vec::new(),
            answered: [Answers::default(), Answers::default()],
            pending_rate: None,
            clear_at: None,
            raced: false,
            newest: 0,
            last_event: None,
            idle_since: None,
            limit_until: None,
            limit_at: 0,
            limit_met: false,
        }
    }

    /// Whether a plan limit holds the session.
    pub(crate) fn held(&self) -> bool {
        self.limit_until.is_some()
    }

    /// Whether a rate limit waits for its minute.
    pub(crate) fn rate_pending(&self) -> bool {
        self.pending_rate.is_some()
    }

    /// Moves to `next` once no prompt is open; with one open the session stays blocked.
    fn settle(&mut self, next: State) -> bool {
        if self.blocks.is_empty() {
            self.state = next;
            true
        } else {
            self.state = State::Blocked;
            false
        }
    }

    /// Closes the prompts of the agents `pick` selects, but not those opened after `ts`: an
    /// event stamped before a prompt never clears it (R12).
    fn close(&mut self, ts: u64, pick: impl Fn(Agent) -> bool) {
        self.blocks.retain(|b| b.since > ts || !pick(b.agent));
    }

    fn open(&mut self, agent: Agent, ts: u64, call: Call) {
        if self.answered[at(agent)].covers(call, ts) {
            return;
        }
        match self
            .blocks
            .iter_mut()
            .find(|b| b.agent == agent && b.call.same(call))
        {
            Some(b) => b.call.id = b.call.id.or(call.id),
            None => self.blocks.push(Block {
                agent,
                since: ts,
                call,
            }),
        }
        self.state = State::Blocked;
    }

    /// Applies one hook event (R12).
    pub(crate) fn apply(&mut self, ev: Event) {
        self.newest = self.newest.max(ev.ts);
        self.last_event = Some(self.last_event.unwrap_or(0).max(ev.ts));
        match ev.kind {
            Kind::Block(call) => self.open(ev.agent, ev.ts, call),
            Kind::Notice => {
                if self.blocks.is_empty() {
                    let call = Call {
                        tool: None,
                        detail: 0,
                        id: None,
                    };
                    self.open(ev.agent, ev.ts, call);
                }
            }
            Kind::Post(call) => self.post(ev, call),
            Kind::Prompt => {
                self.close(ev.ts, |a| a == Agent::Main);
                if !self.blocks.iter().any(|b| b.agent == Agent::Main) {
                    self.pending_rate = None;
                    // A turn that began after the limit line ends the hold (R14).
                    if ev.ts > self.limit_at {
                        self.release();
                    }
                    self.settle(State::Working);
                }
            }
            Kind::SubStart | Kind::Compact | Kind::Start(Source::Compact) => {
                self.settle(State::Working);
            }
            Kind::SubStop => {
                self.answered[1] = Answers {
                    ended: Some(ev.ts),
                    results: Vec::new(),
                };
                if self.blocks.iter().any(|b| b.agent == Agent::Sub) {
                    self.close(ev.ts, |a| a == Agent::Sub);
                    self.settle(State::Working);
                }
            }
            Kind::Start(_) => {
                self.close(ev.ts, |_| true);
                if self.settle(State::Idle) {
                    self.answered = [Answers::default(), Answers::default()];
                }
            }
            Kind::Stop(background) => {
                self.answered[0].ended = Some(self.answered[0].ended.unwrap_or(0).max(ev.ts));
                if background {
                    self.close(ev.ts, |a| a == Agent::Main);
                    self.settle(State::Working);
                } else {
                    self.close(ev.ts, |_| true);
                    if self.settle(State::Done) {
                        self.answered = [Answers::default(), Answers::default()];
                        self.answered[0].ended = Some(ev.ts);
                    }
                }
            }
            Kind::Fail => {
                self.answered[0].ended = Some(self.answered[0].ended.unwrap_or(0).max(ev.ts));
                self.close(ev.ts, |_| true);
                self.settle(State::Error);
            }
            Kind::FailRate => {
                self.pending_rate = Some(ev.ts);
                self.clear_at = None;
            }
            Kind::Idle => {
                self.raced |= self.pending_rate.is_some() && self.clear_at.is_some();
                if self.state == State::Working && self.pending_rate.is_none() {
                    self.settle(State::Done);
                }
            }
            Kind::Nop => {}
        }
        // A plan limit holds until its reset: the line is read again at every poll and settles the
        // session back into it, unless a prompt is open on the person (R12, R14).
        if self.limit_until.is_some() && self.blocks.is_empty() {
            self.state = State::Limit;
        }
    }

    /// A result closes the prompt of its own call, else a notice's; then the session works
    /// again unless another prompt is open (decision 10).
    fn post(&mut self, ev: Event, call: Call) {
        let a = &mut self.answered[at(ev.agent)];
        if a.results.len() == 64 {
            a.results.remove(0);
        }
        a.results.push((call, ev.ts));
        let resolves = |b: &Block| b.agent == ev.agent && b.since <= ev.ts;
        let own = self
            .blocks
            .iter()
            .position(|b| resolves(b) && b.call.tool.is_some() && b.call.same(call));
        let any = self
            .blocks
            .iter()
            .position(|b| resolves(b) && (b.call.tool.is_none() || b.call.same(call)));
        if let Some(i) = own.or(any) {
            self.blocks.remove(i);
        }
        self.settle(State::Working);
    }

    /// The session file was written by a step: `idle` at `now`, or busy.
    pub(crate) fn file(&mut self, idle: bool, now: u64) {
        self.idle_since = idle.then_some(now);
        if !idle {
            self.newest = self.newest.max(now);
            // A busy status newer than the line is a turn begun after it.
            if now > self.limit_at {
                self.release();
            }
        }
    }

    /// Why a transcript line stamped `ts` cannot be followed plainly, if it cannot: an
    /// event or a busy status newer than the line makes it stale to the app (R14).
    fn stale(&self, ts: u64) -> Option<&'static str> {
        (ts <= self.newest).then_some("a transcript line was stamped no later than an event")
    }

    /// A transcript line that is an API error (R14), stamped `ts`. The line is newer than
    /// everything the session did, so a session that is working, resting or done takes the
    /// error at once; one that waits on a prompt holds the line back.
    pub(crate) fn error_line(&mut self, ts: u64) -> Result<(), &'static str> {
        if let Some(why) = self.stale(ts) {
            return Err(why);
        }
        match self.state {
            // The newest error line replaces the limit line, which was the last one read.
            State::Idle | State::Working | State::Done | State::Error | State::Limit => {
                self.release();
                self.state = State::Error;
                Ok(())
            }
            State::Blocked => Err("a transcript line the state machine does not answer plainly"),
        }
    }

    /// The plan limit no longer holds the session, which stays as it is: the line is read no
    /// more, so the clock going back brings nothing back.
    fn release(&mut self) {
        self.limit_until = None;
        self.limit_met = false;
    }

    /// A transcript line that is a plan-limit rejection resetting at `resets` (R14): the
    /// session is limited until then. A line near the reset may be read after it.
    pub(crate) fn limit_line(
        &mut self,
        ts: u64,
        now: u64,
        resets: u64,
    ) -> Result<(), &'static str> {
        if let Some(why) = self.stale(ts) {
            return Err(why);
        }
        if now.saturating_add(super::RESET_SLACK_MS) >= resets {
            return Err("the plan limit may have lifted");
        }
        match self.state {
            State::Idle | State::Working | State::Done | State::Error | State::Limit => {
                self.state = State::Limit;
                self.limit_until = Some(resets);
                self.limit_at = ts;
                self.limit_met = true;
                self.pending_rate = None;
                Ok(())
            }
            // A prompt open on the person is cleared only by evidence that it resolved (R12),
            // and a limit line is none; the limit takes the session when the prompt closes.
            State::Blocked => {
                self.limit_until = Some(resets);
                self.limit_at = ts;
                self.limit_met = true;
                self.pending_rate = None;
                Ok(())
            }
        }
    }

    /// A real prompt in the transcript, stamped `ts`: it closes the main agent's prompts opened
    /// before it (R12) and ends a rate limit's wait (R14).
    pub(crate) fn user_line(&mut self, ts: u64) -> Result<(), &'static str> {
        if matches!(self.state, State::Error | State::Limit) {
            return Err("a prompt line came for a session in an error or a limit");
        }
        if self.pending_rate.is_some_and(|p| ts > p) {
            self.clear_at = Some(ts + READ_LAG_MS);
        }
        let before = self.blocks.len();
        self.blocks
            .retain(|b| b.since >= ts || b.agent != Agent::Main);
        self.answered[0].ended = Some(self.answered[0].ended.unwrap_or(0).max(ts));
        if self.blocks.len() < before {
            self.settle(State::Working);
        }
        Ok(())
    }

    /// An assistant reply in the transcript, stamped `ts`: a rate limit's retry went on.
    pub(crate) fn reply_line(&mut self, ts: u64) -> Result<(), &'static str> {
        let Some(p) = self.pending_rate else {
            return Ok(());
        };
        if ts > p {
            // A reply within a poll of the minute's end may be read after the error fires.
            if ts + 2_000 >= p + RATE_SILENCE_MS {
                return Err("a reply came as the rate limit's minute ended");
            }
            self.clear_at = Some(ts + READ_LAG_MS);
        }
        Ok(())
    }

    /// Whether an event landed while a transcript line's effect was still on its way to the
    /// app, so that what the event did is not said. Reading it clears the mark.
    pub(crate) fn raced(&mut self) -> bool {
        std::mem::take(&mut self.raced)
    }

    /// What the clocks do by `now` (R14, R15): a rate limit's minute ends in an error, a
    /// working session whose file went idle with no event since is anchored, and a plan limit
    /// lifts at its reset. `Err` when the clock went back past a limit that would hold again.
    pub(crate) fn tick(&mut self, now: u64) -> Result<(), &'static str> {
        if self.clear_at.is_some_and(|c| now >= c) {
            self.clear_at = None;
            self.pending_rate = None;
        }
        if let Some(p) = self.pending_rate
            && now >= p.saturating_add(RATE_SILENCE_MS)
        {
            self.pending_rate = None;
            self.settle(State::Error);
        }
        if self.state == State::Working
            && self.pending_rate.is_none()
            && let Some(u) = self.idle_since
            && self.last_event.is_none_or(|e| e <= u)
            && now >= u.saturating_add(IDLE_FALLBACK_MS)
        {
            self.state = State::Idle;
        }
        if let Some(until) = self.limit_until {
            if now >= until {
                self.limit_until = None;
                if self.state == State::Limit {
                    self.settle(State::Idle);
                }
            }
        } else if self.limit_met
            && now.saturating_add(super::RESET_SLACK_MS) < LIMIT_RESETS_S * 1_000
        {
            return Err("the clock went back to before a plan limit lifted");
        }
        Ok(())
    }
}
