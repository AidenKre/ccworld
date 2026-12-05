//! What the run itself knows about its sessions, for the rules that compare the screen with
//! the model. It follows the inputs the app was given: sessions starting, restarting and
//! vanishing, the hook events the state machine answers plainly, clock waits, focus, window
//! sizes and arrow keys. A step whose effect it cannot tell without running the app's own
//! rules (a key that opens a dialog, a damaged file, a second prompt while one is open) ends
//! its say for the rest of the run, and [`Oracle::lost_because`] says which one.
//!
//! Must not know: files, the app or the screen.

use ccworld::app::run::TICK_MS;
use ccworld::ui::compose::{Fit, fit};
use ccworld_term::{Caps, Key};

use super::payload::LIMIT_LASTS_MS;
use super::steps::{DirMode, Ev, Fault, FileKind, FocusMode, Line, NAMES, Step};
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
/// Ticks after an error or limit line is written before the screen is held to the oracle: the
/// app reads transcripts on the file scan that runs once a second.
const TRANSCRIPT_TICKS: u32 = 8;
/// How close to the plan's reset the oracle stops saying a limit holds: the app compares the
/// reset with its own clock a few ticks after the line is written, and lifts the limit then.
const RESET_SLACK_MS: u64 = 2_000;

/// What the run knows about its sessions. It speaks only while the window shows the coarse
/// picture; a window too small shows only a notice.
pub(crate) struct Oracle {
    /// Why the oracle gave up; permanent.
    lost: Option<&'static str>,
    /// The name (an index of `NAMES`) and state of each slot's session, when it has started.
    slots: [Option<(u8, State)>; SLOTS],
    /// Ticks the screen still needs to follow the last steps.
    wait: u32,
    /// Whether a key may have moved the selection.
    moved: bool,
    /// Slots whose event file ends in a torn line: the next line written is glued onto it and
    /// the reader skips both, so the next event of the slot is lost.
    torn: [bool; SLOTS],
    /// The screen's size.
    size: (u16, u16),
    /// What the terminal supports, which decides when the picture fits.
    caps: Caps,
    /// Milliseconds the run's clock has gone on since it started; a jump ends the oracle.
    clock_ms: u64,
}

impl Oracle {
    /// An oracle for a run on a screen of `size` with no session.
    pub(crate) fn new(size: (u16, u16)) -> Oracle {
        Oracle {
            lost: None,
            slots: [None; SLOTS],
            wait: 0,
            moved: false,
            torn: [false; SLOTS],
            size,
            caps: Caps::default(),
            clock_ms: 0,
        }
    }

    /// The terminal supports `caps`.
    pub(crate) fn set_caps(&mut self, caps: Caps) {
        self.caps = caps;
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
        self.follow(step);
        // A step carried out takes one tick, a wait as long as it says.
        let took = match *step {
            Step::Wait(ms) => u64::from(ms),
            _ => TICK_MS,
        };
        self.clock_ms += took;
        let limited = self.slots.iter().flatten().any(|(_, s)| *s == State::Limit);
        if limited && self.clock_ms + RESET_SLACK_MS >= LIMIT_LASTS_MS {
            self.lose("the plan limit may have lifted");
        }
    }

    /// The effect of `step` on what the oracle knows, bar the clock.
    fn follow(&mut self, step: &Step) {
        match *step {
            Step::Start { slot, name } => self.start(slot, name),
            Step::Hook { slot, ev } => self.hook(slot, ev),
            Step::Gone { slot, .. } => self.vanish(slot),
            Step::Tear { slot } => {
                if let Some(torn) = self.torn.get_mut(usize::from(slot)) {
                    *torn = true;
                }
            }
            Step::Wait(_)
            | Step::Focus(_)
            | Step::Hooks(_)
            | Step::Dir(DirMode::Normal)
            | Step::Fault(
                Fault::SwitchFails(_)
                | Fault::NotifyFails(_)
                | Fault::Remote(_)
                | Fault::PresentFails
                | Fault::TextScale
                | Fault::Focus(FocusMode::Empty | FocusMode::Never),
            ) => {}
            Step::Fault(Fault::Focus(FocusMode::Own)) => {
                self.lose("a focus answer may have anchored a finished ship");
            }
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
                slot,
                line: line @ (Line::Error | Line::Limit),
            } => self.transcript(slot, line),
            Step::Transcript {
                line: Line::Compact,
                ..
            } => self.lose("the transcript says a compaction"),
            Step::Transcript {
                slot,
                line: Line::User,
            } => self.prompt_line(slot),
            Step::Transcript {
                line: Line::Torn(_),
                ..
            } => self.lose("a transcript line was torn and the next is glued to it"),
            Step::Transcript { .. } => {}
            Step::Jump(_) => self.lose("the clock jumped"),
            Step::Bytes { ref bytes, .. } => self.bytes(bytes),
            Step::Storm(ref sizes) => {
                if let Some(&size) = sizes.last() {
                    self.size = size;
                    self.settle(RESIZE_TICKS);
                }
            }
            Step::FocusSession(_) => self.lose("a click on a notice may have switched windows"),
        }
    }

    /// The state the oracle has for the session in `slot`, if it has started and is not gone.
    pub(crate) fn state_of(&self, slot: u8) -> Option<State> {
        let at = self.slots.get(usize::from(slot))?;
        at.map(|(_, state)| state)
    }

    /// A transcript line that says the session's turn ended in an error, or hit the plan
    /// limit, as the app's fallback rules read it: the line is newer than anything the session
    /// did, so a session that is working, resting or done takes the state at once. One that
    /// waits on a prompt holds the line back, and one already limited keeps its limit.
    fn transcript(&mut self, slot: u8, line: Line) {
        let Some(Some((name, now))) = self.slots.get(usize::from(slot)).copied() else {
            return self.lose("a transcript line came for a session that is not there");
        };
        let next = match (line, now) {
            (Line::Error, State::Idle | State::Working | State::Done | State::Error) => {
                State::Error
            }
            (Line::Limit, State::Idle | State::Working | State::Done | State::Error)
                if self.clock_ms + RESET_SLACK_MS < LIMIT_LASTS_MS =>
            {
                State::Limit
            }
            _ => return self.lose("a transcript line the state machine does not answer plainly"),
        };
        self.slots[usize::from(slot)] = Some((name, next));
        self.settle(TRANSCRIPT_TICKS);
    }

    /// A real prompt line in the transcript of `slot`: it answers an open prompt (decision 10),
    /// so a blocked session works again. Done, working and idle sessions stay as they are; what
    /// it does to an error is not said plainly.
    fn prompt_line(&mut self, slot: u8) {
        let Some(Some((name, now))) = self.slots.get(usize::from(slot)).copied() else {
            return;
        };
        match now {
            State::Blocked => {
                self.slots[usize::from(slot)] = Some((name, State::Working));
                self.settle(TRANSCRIPT_TICKS);
            }
            State::Error | State::Limit => {
                self.lose("a prompt line came for a session in an error or a limit");
            }
            _ => {}
        }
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
                // The start event is lost on a torn line; the session file still says idle,
                // which only matches what a session that had no earlier state shows.
                let lost = std::mem::take(&mut self.torn[usize::from(slot)]) && at.is_some();
                // A plan limit holds until its reset, restart or not.
                let limited = at.is_some_and(|(_, state)| state == State::Limit);
                *at = Some((name, State::Idle));
                if limited {
                    self.lose("a limited session restarted");
                }
                if lost {
                    self.lose("a restart's event was lost to a torn line");
                }
                self.settle(START_TICKS);
            }
            Some(_) if !plain => self.lose("a session has a name the labels cannot be matched to"),
            Some(_) => self.lose("two sessions share a name"),
            None => self.lose("a session started beyond the plain three"),
        }
    }

    /// Raw bytes may decode to any keys, so the selection is unknown; a byte that can be a key of
    /// a dialog, or the click of a notice, ends the oracle's say like the key itself does.
    fn bytes(&mut self, bytes: &[u8]) {
        self.moved = true;
        let dialog = bytes.iter().any(|b| b"qrs\r\n\x03".contains(b));
        if dialog || bytes.windows(4).any(|w| w == b"]99;") {
            self.lose("raw bytes may have pressed a dialog key or clicked a notice");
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
        if std::mem::take(&mut self.torn[usize::from(slot)]) {
            return;
        }
        let next = match (ev, now) {
            (Ev::Junk(_), _) => return,
            (Ev::Start, State::Limit) => return self.lose("a limited session restarted"),
            (Ev::Start, _) => State::Idle,
            (Ev::Prompt, State::Idle | State::Done | State::Error | State::Working)
            | (Ev::Resolve, State::Idle | State::Working | State::Blocked)
            | (Ev::SubStart | Ev::Compact, State::Idle | State::Working) => State::Working,
            (Ev::Permission | Ev::Question | Ev::Plan, State::Idle | State::Working) => {
                State::Blocked
            }
            (Ev::Stop, State::Idle | State::Working | State::Blocked | State::Done)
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
        // The labels and the panel of the fine picture are drawn in enlarged text on rows twice
        // as far apart, which rules 2 and 3 do not read yet; only the coarse picture is judged.
        let reads = fit(self.size.0, self.size.1, self.caps) == Fit::Coarse;
        if self.lost.is_some() || self.wait > 0 || !reads {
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
mod term_tests;
#[cfg(test)]
mod tests;
