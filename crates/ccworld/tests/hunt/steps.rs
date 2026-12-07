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
mod files;
mod r#gen;
mod motif;
mod swarm;

pub(crate) use corpus::NAMES;
pub(crate) use files::STRAYS;
pub(crate) use r#gen::{drawn, generate, is_tame};
pub(crate) use motif::{MOTIFS, Motif};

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
    /// A payload that is hostile as JSON or as input but names no event a state rule answers:
    /// the shape is the seed modulo the number of shapes.
    Hostile(u64),
    /// `PermissionRequest` for a second shell command, a call of its own.
    PermissionB,
    /// `PermissionRequest` from the subagent.
    PermissionSub,
    /// `PostToolUse` of the second shell command.
    ResolveB,
    /// `PostToolUse` from the subagent.
    ResolveSub,
    /// `PostToolUseFailure` of whatever the session last waited on.
    ResolveFail,
    /// `Stop` while a background task runs.
    StopBg,
    /// `StopFailure` for a rate limit.
    FailRate,
    /// `Notification` `permission_prompt`.
    PermNote,
    /// `SessionStart`, source `resume`.
    Resume,
    /// `SessionStart`, source `clear`.
    Clear,
    /// `SessionStart`, source `compact`.
    CompactStart,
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
    /// An assistant line that names one of the models (an index of `payload::MODELS`).
    Model(u8),
    /// A system line that says how long the turn lasted.
    TurnEnd,
    /// An assistant line that is a rate limit with no quota in it.
    NoQuota,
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

/// A file or directory laid beside the session files, under a pid of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stray {
    /// A valid file one byte over the size limit: skipped.
    Oversize,
    /// A directory named like a session file: skipped.
    Dir,
    /// A valid file nobody may read: skipped, unless the app read it before, when its last good
    /// read stands in.
    Locked,
    /// A `<pid>.<tag>.key` file beside where the session file would be: never opened.
    Key,
    /// A file whose session id cannot name a file: skipped.
    BadId,
    /// A file whose pid is not the one in its name: skipped.
    Mismatch,
    /// A valid file of exactly the size limit.
    Exact,
    /// A link to a valid file.
    Link,
    /// A valid file that claims a slot's session id.
    Twin,
    /// A valid file that started ten seconds before its process did.
    Early10,
    /// A valid file that started eleven seconds before its process did.
    Early11,
}

impl Stray {
    /// Every kind.
    pub(crate) const ALL: [Stray; 11] = [
        Stray::Oversize,
        Stray::Dir,
        Stray::Locked,
        Stray::Key,
        Stray::BadId,
        Stray::Mismatch,
        Stray::Exact,
        Stray::Link,
        Stray::Twin,
        Stray::Early10,
        Stray::Early11,
    ];

    /// Whether the app is meant to take the file for a session, so that a ship may appear. A
    /// start eleven seconds off is a reused pid (R10), so `Early11` never shows.
    pub(crate) fn may_show(self) -> bool {
        matches!(
            self,
            Stray::Exact | Stray::Link | Stray::Twin | Stray::Early10
        )
    }
}

/// What is done to a session's event file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum EvShape {
    /// The file grows past the size at which the next append renames it.
    Rotate,
    /// The file is removed.
    Delete,
    /// A whole line of this many bytes (the shortest it can be when 0) that names no event.
    Line(u16),
    /// These bytes, ended by a newline.
    Bytes(Vec<u8>),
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
    /// A stray file `n` of this kind is laid among the session files.
    Stray { n: u8, shape: Stray },
    /// The session's event file is changed.
    Events { slot: u8, shape: EvShape },
    /// The modification times of the session's event files and snapshot are set back this many
    /// seconds from the run's clock.
    Age { slot: u8, secs: u32 },
    /// The session's status line snapshot is replaced by this text.
    Snapshot { slot: u8, text: String },
    /// The `date` command answers as zone script `n` says.
    Zone(u8),
    /// ccworld is stopped and started again over the same files, mid-run.
    Restart,
    /// `/clear` in the session of the slot: the process keeps its pid and the session gets a new
    /// id, with a fresh `SessionStart`.
    Clear { slot: u8 },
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
            Ev::Permission
                | Ev::PermissionB
                | Ev::PermissionSub
                | Ev::PermNote
                | Ev::Question
                | Ev::Plan
                | Ev::Fail
                | Ev::FailRate
                | Ev::Stop
                | Ev::StopBg
                | Ev::IdleNote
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
        | Step::Tear { slot }
        | Step::Events { slot, .. }
        | Step::Age { slot, .. }
        | Step::Snapshot { slot, .. }
        | Step::Clear { slot } => Some(*slot),
        _ => None,
    }
}

mod simplify;
pub(crate) use simplify::{rewrites, simplify};

#[cfg(test)]
mod file_tests;
#[cfg(test)]
mod tests;
