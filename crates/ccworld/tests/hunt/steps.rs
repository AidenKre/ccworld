//! What a random run is made of: a list of steps, each plain data, so that a run replays from
//! its steps alone and the shrinker can cut and simplify them. The generator that draws a run
//! from a seed lives here too.
//!
//! Must not know: how a step is carried out (files, app, screen) or what the rules say.

use ccworld::world::rng::Rng;
use ccworld_term::Key;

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

/// Names a session may carry: plain ones first (the oracle needs those), then the odd ones.
pub(crate) const NAMES: [&str; 12] = [
    "harbour",
    "dockside",
    "lantern",
    "",
    "   ",
    "🚢⚓🌊🌊🌊",
    "港口の船と灯台守りの記録",
    "bell\u{7}ring\u{1b}[31mred\u{9b}2J",
    "tab\there\nnew\rline",
    "e\u{301}e\u{301}\u{200d}\u{202e}rtl",
    "wide-name-that-goes-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on-and-on",
    "../../etc/passwd",
];

/// The terminal's size before any resize, and the smallest that shows the picture.
pub(crate) const SIZE: (u16, u16) = (136, 40);

/// The least a run waits at its end, in milliseconds: the screen follows a start in 5.4 s.
const FINAL_WAIT: u32 = 10_000;

/// The widest window the generator makes, past the picture's width so that it is centred.
const WIDEST: u16 = 200;

/// A number in `[0, n)`.
pub(crate) fn pick(r: &mut Rng, n: usize) -> usize {
    usize::try_from(r.below(u32::try_from(n).unwrap_or(u32::MAX))).unwrap_or(0)
}

/// A number in `[lo, hi)` that fits a terminal's size.
fn span(r: &mut Rng, lo: u16, hi: u16) -> u16 {
    u16::try_from(r.range(i32::from(lo), i32::from(hi))).unwrap_or(lo)
}

/// Whether a run drawn from `seed` is a tame one, whose every state the rules can check.
pub(crate) fn is_tame(seed: u64) -> bool {
    Rng::new(seed).below(4) == 0
}

/// The run `seed` stands for, the same on every machine. A wild run opens as a tame one does,
/// for a third of its steps and a stretch of waiting, so that the screen is held to what the
/// run knows before the damage starts.
pub(crate) fn generate(seed: u64, p: Profile) -> Vec<Step> {
    let mut r = Rng::new(seed);
    let tame = r.below(4) == 0;
    let slots = if tame {
        3
    } else {
        [2, 4, 16, 40][pick(&mut r, 4)]
    };
    let count = 4 + r.below(p.steps.saturating_sub(3));
    let opening = if tame { count } else { count / 3 };
    let plain = slots.min(3);
    let mut states = vec![0; plain];
    let mut steps = Vec::new();
    for _ in 0..opening {
        let slot = u8::try_from(pick(&mut r, plain)).unwrap_or(0);
        steps.push(tame_step(&mut r, slot, &mut states, p));
    }
    let mut started: Vec<bool> = (0..slots)
        .map(|i| states.get(i).is_some_and(|s| *s != 0))
        .collect();
    if opening > 0 && !tame {
        steps.push(Step::Wait(FINAL_WAIT + r.below(p.wait)));
    }
    for _ in opening..count {
        steps.push(wild_step(&mut r, &mut started, p));
    }
    // The last state of the run gets time to show and to be judged.
    steps.push(Step::Wait(FINAL_WAIT + r.below(p.wait)));
    steps
}

/// A step the oracle can follow: sessions start, are prompted, wait on the person, go on and
/// end their turns. `states` holds each slot's: 0 not started, 1 idle, 2 working, 3 blocked,
/// 4 turn ended.
fn tame_step(r: &mut Rng, slot: u8, states: &mut [u8], p: Profile) -> Step {
    let state = &mut states[usize::from(slot)];
    let ev = |ev| Step::Hook { slot, ev };
    let (hook, next) = match *state {
        0 => {
            *state = 1;
            return Step::Start { slot, name: slot };
        }
        1 | 4 => (Ev::Prompt, 2),
        2 => match pick(r, 6) {
            0 => (Ev::Permission, 3),
            1 => (Ev::Question, 3),
            2 => (Ev::Plan, 3),
            3 => (Ev::Stop, 4),
            4 => (Ev::Fail, 4),
            _ => (Ev::IdleNote, 4),
        },
        _ if r.below(4) == 0 => (Ev::Stop, 4),
        _ => (Ev::Resolve, 2),
    };
    match r.below(6) {
        0 | 1 => {
            *state = next;
            ev(hook)
        }
        2 if r.below(2) == 0 => Step::Press([Key::Tab, Key::Up, Key::Left][pick(r, 3)]),
        2 => Step::Focus(r.below(2) == 0),
        3 if r.below(2) == 0 => Step::Resize(SIZE.0, SIZE.1),
        3 => Step::Resize(span(r, SIZE.0, WIDEST), span(r, SIZE.1, SIZE.1 + 30)),
        _ => Step::Wait(2_000 + r.below(p.wait)),
    }
}

/// The slot a wild step is about. A start mostly takes one of the three the oracle follows; any
/// other step mostly goes to a session that has started, so that it is answered.
fn wild_slot(r: &mut Rng, started: &[bool], starting: bool) -> u8 {
    let live: Vec<usize> = (0..started.len()).filter(|&i| started[i]).collect();
    let at = if starting && r.below(4) != 0 {
        pick(r, started.len().min(3))
    } else if !starting && !live.is_empty() && r.below(4) != 0 {
        live[pick(r, live.len())]
    } else {
        pick(r, started.len())
    };
    u8::try_from(at).unwrap_or(0)
}

/// Any step at all, the likelier ones first.
fn wild_step(r: &mut Rng, started: &mut [bool], p: Profile) -> Step {
    // Nothing can be said of a session before one starts.
    let roll = if started.contains(&true) {
        r.below(100)
    } else {
        0
    };
    let slot = wild_slot(r, started, roll < 12);
    // Most sessions get the plain name of their slot, so that the oracle can follow them; the
    // odd names come often enough to be tried.
    let plain = r.below(4) != 0 && slot < 3;
    let name = if plain {
        slot
    } else {
        u8::try_from(pick(r, NAMES.len())).unwrap_or(0)
    };
    let seed = r.next_u64();
    match roll {
        0..=11 => {
            started[usize::from(slot)] = true;
            Step::Start { slot, name }
        }
        12..=33 => Step::Hook {
            slot,
            ev: any_event(r, seed),
        },
        34..=40 => Step::File {
            slot,
            kind: [
                FileKind::Busy,
                FileKind::Idle,
                FileKind::Torn(seed),
                FileKind::Garbage(seed),
            ][pick(r, 4)],
        },
        41..=50 => Step::Transcript {
            slot,
            line: any_line(r, seed, p.huge),
        },
        51..=55 => Step::Gone {
            slot,
            crash: r.below(2) == 0,
        },
        56..=57 => Step::Tear { slot },
        58..=71 => Step::Wait(200 + r.below(p.wait)),
        72..=75 => Step::Jump(r.range(-7_200, 86_400 * 3)),
        76..=88 => Step::Press(any_key(r)),
        89..=91 => Step::Focus(r.below(2) == 0),
        92..=95 if r.below(2) == 0 => Step::Resize(span(r, SIZE.0, WIDEST), span(r, SIZE.1, 70)),
        92..=95 => Step::Resize(span(r, 10, SIZE.0 + 1), span(r, 5, 70)),
        96..=97 => Step::Hooks(r.below(2) == 0),
        _ => Step::Dir([DirMode::Normal, DirMode::ReadOnly, DirMode::IsFile][pick(r, 3)]),
    }
}

/// Any hook event.
fn any_event(r: &mut Rng, seed: u64) -> Ev {
    const ALL: [Ev; 13] = [
        Ev::Start,
        Ev::Prompt,
        Ev::Permission,
        Ev::Question,
        Ev::Plan,
        Ev::Resolve,
        Ev::Stop,
        Ev::Fail,
        Ev::IdleNote,
        Ev::SubStart,
        Ev::SubStop,
        Ev::Compact,
        Ev::End,
    ];
    if r.below(12) == 0 {
        Ev::Junk(seed)
    } else {
        ALL[pick(r, ALL.len())]
    }
}

/// Any transcript line, a huge one rarely.
fn any_line(r: &mut Rng, seed: u64, huge: u32) -> Line {
    match r.below(20) {
        0..=3 => Line::User,
        4..=8 => Line::Tool,
        9..=10 => Line::Error,
        11..=12 => Line::Limit,
        13 => Line::Compact,
        14..=15 => Line::Torn(seed),
        16..=17 => Line::Garbage(seed),
        _ => Line::Huge(1 + r.below(huge)),
    }
}

/// Any key, the quit keys rarely: a run that quits is over.
fn any_key(r: &mut Rng) -> Key {
    const CHARS: [char; 10] = ['r', 's', 'j', 'k', 'x', ' ', '港', '🚢', '\u{7}', '\u{1b}'];
    match r.below(40) {
        0 => Key::Char('q'),
        1 => Key::CtrlC,
        2..=5 => Key::Enter,
        6..=8 => Key::Tab,
        9 => Key::BackTab,
        10..=12 => Key::Esc,
        13..=14 => Key::Backspace,
        15..=18 => Key::Up,
        19..=22 => Key::Down,
        23..=26 => Key::Left,
        27..=30 => Key::Right,
        _ => Key::Char(CHARS[pick(r, CHARS.len())]),
    }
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
