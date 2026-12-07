//! The oracle's per-slot bookkeeping: what a slot remembers besides its state machine, and how
//! a hook event of the run becomes an event of that machine.
//!
//! Must not know: files, the app or the screen.

use super::machine::{Agent, Call, Kind, Machine, Source, Tool};
use crate::rules::State;
use crate::steps::Ev;

/// Ticks until the app has surely read a file laid among the session files: it scans them once a
/// second, which is five ticks, and acts on the tick after.
pub(super) const FIND_TICKS: u32 = 6;

/// One session slot.
pub(super) struct Slot {
    /// The name (an index of `NAMES`) of the session last started here.
    pub(super) name: u8,
    /// Whether a session was ever started here, and whether its process is dead.
    pub(super) life: Life,
    /// The session, when the app has it.
    pub(super) m: Option<Machine>,
    /// Ticks the screen still needs to follow the last steps.
    pub(super) wait: u32,
    /// Ticks a step asked the screen to be given, beyond what a change of state needs.
    pub(super) want: u32,
    /// Ticks the session has been in a picture that draws it, up to the time it needs to sail in.
    pub(super) drawn: u32,
    /// Ticks the session has been there, up to [`FIND_TICKS`]: until then the app may not have
    /// found it, so a picture drawn meanwhile may not have had its ship.
    pub(super) found: u32,
    /// The states the session showed during the window.
    pub(super) seen: Vec<State>,
    /// Whether the session was not there when the window opened.
    pub(super) came: bool,
    /// Whether the event file ends in a torn line: the next line written is glued onto it and
    /// the reader skips both, so the next event of the slot is lost.
    pub(super) torn: bool,
    /// Whether the transcript ends in a half line: the next line written is lost with it.
    pub(super) glued: bool,
    /// Questions the session asked; each answer carries its own id.
    pub(super) asked: u32,
    /// The tool the session last waited on, which a plain result answers.
    pub(super) last: Tool,
    /// Ticks until a line that matters, written last, has surely been read by the app.
    pub(super) unread: u32,
    /// Transcript lines written for the slot: any may tell the app its branch, and a branch
    /// changes how clashing names are told apart.
    pub(super) lines: u32,
    /// The latest stamp of a transcript line written for the slot, 0 before any.
    pub(super) line_at: u64,
    /// When the last event came for the slot while no session was there, for the queue the
    /// app keeps; 0 when none waits.
    pub(super) queued: u64,
    /// When the session last changed state, in milliseconds on the run's clock.
    pub(super) since: u64,
}

impl Slot {
    pub(super) fn new() -> Slot {
        Slot {
            name: 0,
            life: Life::Never,
            m: None,
            wait: 0,
            want: 0,
            drawn: 0,
            found: 0,
            seen: Vec::new(),
            came: false,
            torn: false,
            glued: false,
            asked: 0,
            last: Tool::Bash,
            unread: 0,
            lines: 0,
            line_at: 0,
            queued: 0,
            since: 0,
        }
    }

    /// Notes a transcript line written at `now`, and says whether a line written before it is
    /// stamped no earlier, as after the clock stepped back: the app takes that one for the newer.
    pub(super) fn note_line(&mut self, now: u64) -> bool {
        self.lines += 1;
        let behind = now <= self.line_at;
        self.line_at = self.line_at.max(now);
        behind
    }

    /// An event came for the session: while a transcript line the app has not read yet stands,
    /// the app may apply the event to the state before the line, so the screen may show any state
    /// until the line is read.
    pub(super) fn races_unread_line(&mut self) {
        if self.unread > 0 {
            self.seen.extend(super::ANY);
            self.want = self.want.max(self.unread);
        }
    }

    /// The state the session shows, when it is there.
    pub(super) fn state(&self) -> Option<State> {
        self.m.as_ref().map(|m| m.state)
    }

    /// Every state the session may show another's label with: its own, and while the screen
    /// still follows it, the ones its window has shown.
    pub(super) fn shown(&self) -> Vec<State> {
        let mut all: Vec<State> = self.state().into_iter().collect();
        if self.wait > 0 {
            all.extend(&self.seen);
        }
        all
    }
}

/// Whether a slot ever had a session, and whether its process lives.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Life {
    /// No session was ever started here, so no file exists.
    Never,
    /// A session was started; its file is there unless a step removed it.
    Started,
    /// The process died: its file may stay, but the session is not shown.
    Dead,
}

/// A session that just left but may still be on the screen for a while.
pub(super) struct Ghost {
    pub(super) slot: usize,
    pub(super) name: u8,
    pub(super) ticks: u32,
    /// Whether the app may keep state that a restart inherits (a rate limit's wait, a limit).
    pub(super) inherits: bool,
    /// The states the session may have been shown in when it left, which a restart in the same
    /// slot and name may still find on the screen.
    pub(super) states: Vec<State>,
}

/// Whether a session left `slot` so lately that the app may still hold it: it sees a crash on
/// its next liveness probe and a removed or damaged file on its next scan, and until then a
/// session that starts there again is the one it has, in the state it had.
pub(super) fn just_left(ghosts: &[Ghost], slot: usize) -> bool {
    ghosts.iter().any(|g| g.slot == slot)
}

/// The id of a result that names a call of its own, which no question's id equals.
const OWN_CALL: u32 = u32::MAX;

/// The agent and kind of event `ev` is, for the session `s`, noting the call it names.
pub(super) fn event_of(s: &mut Slot, ev: Ev) -> (Agent, Kind) {
    let bash = |detail| Call {
        tool: Some(Tool::Bash),
        detail,
        id: None,
    };
    let plain = |kind| (Agent::Main, kind);
    // Only a question's answer names the question; any other tool's result has a call of its
    // own, which can never answer an open question (R12, decision 10).
    let result = |call: Call| Call {
        id: Some(if call.tool == Some(Tool::Ask) {
            s.asked
        } else {
            OWN_CALL
        }),
        ..call
    };
    match ev {
        Ev::Start => plain(Kind::Start(Source::Startup)),
        Ev::Resume | Ev::Clear => plain(Kind::Start(Source::Fresh)),
        Ev::CompactStart => plain(Kind::Start(Source::Compact)),
        Ev::Prompt => plain(Kind::Prompt),
        Ev::Permission => {
            s.last = Tool::Bash;
            plain(Kind::Block(bash(1)))
        }
        Ev::PermissionB => plain(Kind::Block(bash(2))),
        Ev::PermissionSub => (Agent::Sub, Kind::Block(bash(1))),
        Ev::PermNote => plain(Kind::Notice),
        Ev::Question => {
            s.asked += 1;
            s.last = Tool::Ask;
            let call = Call {
                tool: Some(Tool::Ask),
                detail: 3,
                id: Some(s.asked),
            };
            plain(Kind::Block(call))
        }
        Ev::Plan => {
            s.last = Tool::Plan;
            let call = Call {
                tool: Some(Tool::Plan),
                detail: 0,
                id: None,
            };
            plain(Kind::Block(call))
        }
        Ev::Resolve | Ev::ResolveFail => {
            let call = match s.last {
                Tool::Bash => bash(1),
                Tool::Ask => Call {
                    tool: Some(Tool::Ask),
                    detail: 3,
                    id: None,
                },
                Tool::Plan => Call {
                    tool: Some(Tool::Plan),
                    detail: 0,
                    id: None,
                },
            };
            plain(Kind::Post(result(call)))
        }
        Ev::ResolveB => plain(Kind::Post(result(bash(2)))),
        Ev::ResolveSub => (Agent::Sub, Kind::Post(result(bash(1)))),
        Ev::Stop => plain(Kind::Stop(false)),
        Ev::StopBg => plain(Kind::Stop(true)),
        Ev::Fail => plain(Kind::Fail),
        Ev::FailRate => plain(Kind::FailRate),
        Ev::IdleNote => plain(Kind::Idle),
        Ev::SubStart => (Agent::Sub, Kind::SubStart),
        Ev::SubStop => (Agent::Sub, Kind::SubStop),
        Ev::Compact => plain(Kind::Compact),
        Ev::End | Ev::Junk(_) | Ev::Hostile(_) => plain(Kind::Nop),
    }
}

/// A stray session file's ship: whether the app has it, and ticks the screen still needs.
#[derive(Clone, Copy, Default)]
pub(super) struct StrayShip {
    /// Whether the file makes a session.
    pub(super) there: bool,
    /// Ticks the screen still needs to follow the file.
    pub(super) wait: u32,
}
