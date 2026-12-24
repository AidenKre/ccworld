//! The words the state machine is fed: whose event it is, the tool call it names and its kind.
//!
//! Must not know: files, the app, the screen or which step an event came from.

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
    pub(super) fn same(self, other: Call) -> bool {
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
