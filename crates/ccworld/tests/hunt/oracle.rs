//! What the run itself knows about its sessions, for the rules that compare the screen with
//! the model. It follows the inputs the app was given: sessions starting, restarting and
//! vanishing, the hook events the state machine answers plainly, clock waits, focus, window
//! sizes and arrow keys. A step whose effect it cannot tell without running the app's own
//! rules (a key that opens a dialog, a damaged file, a second prompt while one is open) ends
//! its say for the rest of the run, and [`Oracle::lost_because`] says which one.
//!
//! Must not know: files, the app or the screen.

use ccworld::ui::compose::{Fit, fit};
use ccworld_term::{Caps, Key};

use super::steps::{DirMode, Ev, FileKind, Line, NAMES, Step};
use crate::rules::{Known, State};

/// Sessions the oracle follows, by slot: the plain names are the first of `NAMES`.
const SLOTS: usize = 3;
/// Ticks after a session starts before the screen is held to the oracle: the app finds its
/// file on a scan that runs once a second, then the ship sails in, and a ship less than half
/// in the picture has no label.
const START_TICKS: u32 = 27;
/// Ticks after a hook event before the screen is held to the oracle.
const HOOK_TICKS: u32 = 2;
/// Ticks after a resize before the screen is held to the oracle.
const RESIZE_TICKS: u32 = 1;
/// Ticks after a session vanished before the screen is held to the oracle: the app finds out
/// from its liveness probe, which looks every ten seconds, then the label follows.
const VANISH_TICKS: u32 = 58;

/// What the run knows about its sessions. It speaks only while the window shows the picture;
/// a window too small shows only a notice.
pub(crate) struct Oracle {
    /// Why the oracle gave up; permanent.
    lost: Option<&'static str>,
    /// The name (an index of `NAMES`) and state of each slot's session, when it has started.
    slots: [Option<(u8, State)>; SLOTS],
    /// Ticks the screen still needs to follow the last steps.
    wait: u32,
    /// Whether a key may have moved the selection.
    moved: bool,
    /// The screen's size.
    size: (u16, u16),
}

impl Oracle {
    /// An oracle for a run on a screen of `size` with no session.
    pub(crate) fn new(size: (u16, u16)) -> Oracle {
        Oracle {
            lost: None,
            slots: [None; SLOTS],
            wait: 0,
            moved: false,
            size,
        }
    }

    /// Why the oracle can no longer say what the sessions are, in one line; `None` while it can.
    pub(crate) fn lost_because(&self) -> Option<&'static str> {
        self.lost
    }

    /// The screen needs at least `ticks` more ticks to follow.
    fn settle(&mut self, ticks: u32) {
        self.wait = self.wait.max(ticks);
    }

    /// Gives up for good, for `why`; the first reason stays.
    fn lose(&mut self, why: &'static str) {
        self.lost.get_or_insert(why);
    }

    /// Notes a step about to be carried out.
    pub(crate) fn step(&mut self, step: &Step) {
        match *step {
            Step::Start { slot, name } => self.start(slot, name),
            Step::Hook { slot, ev } => self.hook(slot, ev),
            Step::Gone { slot, .. } => self.vanish(slot),
            Step::Wait(_)
            | Step::Focus(_)
            | Step::Tear { .. }
            | Step::Hooks(_)
            | Step::Dir(DirMode::Normal) => {}
            Step::Dir(_) => self.lose("the state directory could not be written"),
            Step::Press(key) => self.press(key),
            Step::Resize(cols, rows) => {
                self.size = (cols, rows);
                self.settle(RESIZE_TICKS);
            }
            Step::File {
                kind: FileKind::Busy | FileKind::Idle,
                ..
            } => self.lose("a session file's status was rewritten"),
            Step::File { .. } => self.lose("a session file was damaged"),
            Step::Transcript {
                line: Line::Error | Line::Limit | Line::Compact,
                ..
            } => self.lose("the transcript says an error, a limit or a compaction"),
            Step::Transcript { .. } => {}
            Step::Jump(_) => self.lose("the clock jumped"),
        }
    }

    /// The state the oracle has for the session in `slot`, if it has started and is not gone.
    pub(crate) fn state_of(&self, slot: u8) -> Option<State> {
        let at = self.slots.get(usize::from(slot))?;
        at.map(|(_, state)| state)
    }

    /// The session in `slot` is removed or its process dies.
    fn vanish(&mut self, slot: u8) {
        match self.slots.get_mut(usize::from(slot)) {
            Some(at) => {
                if at.take().is_some() {
                    self.settle(VANISH_TICKS);
                }
            }
            None => self.lose("a session beyond the plain three vanished"),
        }
    }

    /// A session starts in `slot` under `name`, or restarts there.
    fn start(&mut self, slot: u8, name: u8) {
        let taken = self
            .slots
            .iter()
            .enumerate()
            .any(|(i, s)| i != usize::from(slot) && s.is_some_and(|(n, _)| n == name));
        let plain = usize::from(name) < SLOTS;
        match self.slots.get_mut(usize::from(slot)) {
            Some(at) if plain && !taken => {
                *at = Some((name, State::Idle));
                self.settle(START_TICKS);
            }
            Some(_) if !plain => self.lose("a session has a name the labels cannot be matched to"),
            Some(_) => self.lose("two sessions share a name"),
            None => self.lose("a session started beyond the plain three"),
        }
    }

    /// A key that moves the selection leaves it unknown. The keys that open the rename prompt or
    /// the settings, quit, or go to a window may change what is shown or what the app is
    /// given; the rest do nothing while no prompt is open.
    fn press(&mut self, key: Key) {
        match key {
            Key::Tab
            | Key::BackTab
            | Key::Up
            | Key::Down
            | Key::Left
            | Key::Right
            | Key::Char('h' | 'j' | 'k' | 'l') => self.moved = true,
            Key::Enter | Key::CtrlC | Key::Char('r' | 's' | 'q') => {
                self.lose("a key may have opened a dialog or the rename prompt");
            }
            Key::Esc | Key::Backspace | Key::Char(_) => {}
        }
    }

    /// The effect of `ev` on the session in `slot`.
    fn hook(&mut self, slot: u8, ev: Ev) {
        let Some(Some((name, now))) = self.slots.get(usize::from(slot)).copied() else {
            return self.lose("an event came for a session that is not there");
        };
        let next = match (ev, now) {
            (Ev::Junk(_), _) => return,
            (Ev::Start, _) => State::Idle,
            (Ev::Prompt, State::Idle | State::Done | State::Error | State::Working)
            | (Ev::Resolve, State::Idle | State::Working | State::Blocked)
            | (Ev::SubStart | Ev::Compact, State::Idle | State::Working) => State::Working,
            (Ev::Permission | Ev::Question | Ev::Plan, State::Idle | State::Working) => {
                State::Blocked
            }
            (Ev::Stop, State::Idle | State::Working | State::Blocked)
            | (Ev::Stop, State::Done)
            | (Ev::IdleNote, State::Working) => State::Done,
            (Ev::Fail, State::Working | State::Blocked) => State::Error,
            // A subagent coming or going, a compaction or a session ending settles nothing a
            // prompt waits on, and an idle or working session stays so.
            (Ev::SubStart | Ev::SubStop | Ev::Compact | Ev::End, State::Blocked)
            | (Ev::SubStop | Ev::End, State::Idle | State::Working) => now,
            _ => return self.lose("an event the state machine does not answer plainly"),
        };
        self.slots[usize::from(slot)] = Some((name, next));
        self.settle(HOOK_TICKS);
    }

    /// One tick has passed.
    pub(crate) fn tick(&mut self) {
        self.wait = self.wait.saturating_sub(1);
    }

    /// The sessions as the model must have them, once the screen has had time to follow;
    /// `None` when the run cannot say.
    pub(crate) fn known(&self) -> Option<Vec<Known>> {
        let fits = fit(self.size.0, self.size.1, Caps::default()) != Fit::TooSmall;
        if self.lost.is_some() || self.wait > 0 || !fits {
            return None;
        }
        let live: Vec<(u8, State)> = self.slots.iter().flatten().copied().collect();
        if live.is_empty() {
            return None;
        }
        let alone = live.len() == 1 && !self.moved;
        Some(
            live.into_iter()
                .map(|(name, state)| Known {
                    name: NAMES[usize::from(name)].to_string(),
                    state,
                    selected: alone,
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests;
