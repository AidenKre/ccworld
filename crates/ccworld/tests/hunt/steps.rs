//! What a random run is made of: a list of steps, each plain data, so that a run replays from
//! its steps alone and the shrinker can cut and simplify them. The generator that draws a run
//! from a seed is in the submodules.
//!
//! Must not know: how a step is carried out (files, app, screen) or what the rules say.

use ccworld::world::rng::Rng;
use ccworld_term::Key;

mod corpus;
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

/// Simpler versions of a step: smaller numbers, lower slots, the plainest name. Every one
/// differs from the step and is smaller by some count, so repeated use ends.
pub(crate) fn simplify(step: &Step) -> Vec<Step> {
    let mut out = Vec::new();
    match step {
        Step::Start { slot, name } if *name > 0 => out.push(Step::Start {
            slot: *slot,
            name: 0,
        }),
        Step::Wait(ms) if *ms > 200 => {
            out.push(Step::Wait(200));
            out.push(Step::Wait(ms / 2));
        }
        Step::Jump(s) if *s != 0 => out.push(Step::Jump(s / 2)),
        Step::Resize(c, r) if (*c, *r) != SIZE => out.push(Step::Resize(SIZE.0, SIZE.1)),
        Step::Transcript {
            slot,
            line: Line::Huge(kb),
        } if *kb > 1 => {
            out.push(Step::Transcript {
                slot: *slot,
                line: Line::Huge(kb / 2),
            });
        }
        _ => {}
    }
    if let Some(slot) = slot_of(step).filter(|s| *s > 0) {
        out.push(with_slot(step, slot / 2));
    }
    out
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

/// `step` with its slot replaced.
fn with_slot(step: &Step, to: u8) -> Step {
    let mut s = step.clone();
    match &mut s {
        Step::Start { slot, .. }
        | Step::Hook { slot, .. }
        | Step::File { slot, .. }
        | Step::Transcript { slot, .. }
        | Step::Gone { slot, .. }
        | Step::Tear { slot } => *slot = to,
        _ => {}
    }
    s
}

#[cfg(test)]
mod tests;
