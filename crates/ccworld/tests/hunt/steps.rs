//! What a random run is made of: a list of steps, each plain data, so that a run replays from
//! its steps alone and the shrinker can cut and simplify them. The generator that draws a run
//! from a seed is in the submodules.
//!
//! Must not know: how a step is carried out (files, app, screen) or what the rules say.

use ccworld::world::rng::Rng;
use ccworld_term::Key;

mod bytes;
mod corpus;
mod draw;
mod r#gen;
mod motif;
mod swarm;

pub(crate) use corpus::NAMES;
pub(crate) use r#gen::{generate, is_tame};

/// A hook event as Claude Code sends it (`.notes/build/facts-claude.md`, section 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ev {
    /// `SessionStart`, source `startup`.
    Start,
    /// `UserPromptSubmit`.
    Prompt,
    /// `PermissionRequest` for a shell command.
    Permission,
    /// `PreToolUse` of `AskUserQuestion`.
    Question,
    /// `PermissionRequest` of `ExitPlanMode`.
    Plan,
    /// `PostToolUse` of whatever the session last waited on.
    Resolve,
    /// `Stop`.
    Stop,
    /// `StopFailure`, a server error.
    Fail,
    /// `Notification` `idle_prompt`.
    IdleNote,
    /// `SubagentStart`.
    SubStart,
    /// `SubagentStop`.
    SubStop,
    /// `PreCompact`.
    Compact,
    /// `SessionEnd`.
    End,
    /// Bytes that are not a hook payload, drawn from this seed.
    Junk(u64),
}

/// What is written over a session's file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileKind {
    /// Whole file, status `busy`.
    Busy,
    /// Whole file, status `idle`.
    Idle,
    /// A prefix of a whole file, cut where the seed says: a half-written file.
    Torn(u64),
    /// Bytes that are not JSON, drawn from this seed.
    Garbage(u64),
}

/// A line appended to a session's transcript.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Line {
    /// A user line.
    User,
    /// An assistant line with a tool call and usage.
    Tool,
    /// An assistant line that is an API error.
    Error,
    /// An assistant line that is a plan-limit rejection.
    Limit,
    /// A compaction boundary.
    Compact,
    /// Half a line, no newline.
    Torn(u64),
    /// Bytes that are not JSON, then a newline.
    Garbage(u64),
    /// This many KiB of valid lines.
    Huge(u32),
}

/// What the state directory is like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DirMode {
    /// A private directory ccworld may write.
    Normal,
    /// No write permission: nothing can be created or renamed in it.
    ReadOnly,
    /// A regular file stands where the directory should be.
    IsFile,
}

/// What the terminal answers when the app asks which windows have focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FocusMode {
    /// No window of the asked pids has focus.
    Empty,
    /// Every asked window has focus.
    Own,
    /// No answer ever comes.
    Never,
}

/// A way the terminal misbehaves, or a trait it has; each sets a knob that stays until set again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    /// Whether switching to a window fails.
    SwitchFails(bool),
    /// Whether sending a desktop notification fails.
    NotifyFails(bool),
    /// The words `remote_status` gives while switching windows does not work; empty when it does.
    Remote(String),
    /// How focus checks are answered.
    Focus(FocusMode),
    /// The next frame cannot be presented, which ends the run.
    PresentFails,
    /// The terminal enlarges text. A property of the terminal for its whole life, so a run has
    /// it when any step says so, and the step itself changes nothing.
    TextScale,
}

/// One step of a run.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    /// A session starts: its file is written, named from `NAMES`, and `SessionStart` fires.
    Start { slot: u8, name: u8 },
    /// A hook event for a session.
    Hook { slot: u8, ev: Ev },
    /// The session's file is rewritten.
    File { slot: u8, kind: FileKind },
    /// A transcript line is appended.
    Transcript { slot: u8, line: Line },
    /// The session's file is removed, or its process dies and the file stays.
    Gone { slot: u8, crash: bool },
    /// Half an event line is left at the end of the session's event file.
    Tear { slot: u8 },
    /// This many milliseconds pass, one tick every 200.
    Wait(u32),
    /// The clock jumps by this many seconds (negative: back), then one tick.
    Jump(i32),
    /// A key is pressed.
    Press(Key),
    /// The window gains or loses focus.
    Focus(bool),
    /// The terminal is resized (mode 2048 report).
    Resize(u16, u16),
    /// Claude Code's settings gain or lose ccworld's hooks.
    Hooks(bool),
    /// The state directory changes.
    Dir(DirMode),
    /// Raw bytes arrive on the terminal's input, cut into reads at the places `cut` says and
    /// handed to the app over one poll or several, as the real adapter would.
    Bytes {
        /// What the terminal reads.
        bytes: Vec<u8>,
        /// Seeds where the bytes are cut and how the pieces are spread over polls.
        cut: u64,
    },
    /// Several resize reports arrive in one poll, in this order.
    Storm(Vec<(u16, u16)>),
    /// The terminal's behaviour changes.
    Fault(Fault),
    /// A click on a notice the app sent: the one this many places from the first (counting
    /// round), or one it never sent when none was sent.
    FocusSession(u8),
}

/// How much a run does; the smoke run is a small one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Profile {
    /// Most steps in a run.
    pub(crate) steps: u32,
    /// Longest wait, in milliseconds.
    pub(crate) wait: u32,
    /// Largest transcript line burst, in KiB.
    pub(crate) huge: u32,
}

/// The terminal's size before any resize, and the smallest that shows the picture.
pub(crate) const SIZE: (u16, u16) = (136, 40);

/// The least a run waits at its end, in milliseconds: the screen follows a start in 5.4 s.
const FINAL_WAIT: u32 = 10_000;

/// A number in `[0, n)`.
pub(crate) fn pick(r: &mut Rng, n: usize) -> usize {
    usize::try_from(r.below(u32::try_from(n).unwrap_or(u32::MAX))).unwrap_or(0)
}

/// Whether the step may make a session enter an attention state, so that a notice for it is a
/// new event: a prompt to the person, a failure, a turn's end, an error or a limit line.
pub(crate) fn may_notify(step: &Step) -> bool {
    match step {
        Step::Hook { ev, .. } => matches!(
            ev,
            Ev::Permission | Ev::Question | Ev::Plan | Ev::Fail | Ev::Stop | Ev::IdleNote
        ),
        Step::Transcript { line, .. } => matches!(line, Line::Error | Line::Limit),
        _ => false,
    }
}

/// The session slot a step names, when it names one.
pub(crate) fn slot_of(step: &Step) -> Option<u8> {
    match step {
        Step::Start { slot, .. }
        | Step::Hook { slot, .. }
        | Step::File { slot, .. }
        | Step::Transcript { slot, .. }
        | Step::Gone { slot, .. }
        | Step::Tear { slot } => Some(*slot),
        _ => None,
    }
}

mod simplify;
pub(crate) use simplify::{rewrites, simplify};

#[cfg(test)]
mod tests;
