//! What the run itself knows about its sessions, for the rules that compare the screen with
//! the model. Each session has a state machine (`machine`) written from the spec's R12 to
//! R15; this module feeds it the run's steps and the clock, and says what the screen must
//! show. While the app is catching up with a step the oracle names every state the screen may
//! show (before and after), so that the ticks inside a window are judged too. A step whose
//! effect it cannot tell without running the app's own rules (a key that opens a dialog, a
//! second prompt on a limited session, a vanished session coming back) ends its say for the
//! rest of the run, and [`Oracle::lost_because`] says which one.
//!
//! Must not know: files, the app or the screen.

mod machine;
mod reshape;
mod slot;

use ccworld::app::run::TICK_MS;
use ccworld::ui::compose::{Fit, fit};
use ccworld_term::{Caps, Key};

use self::machine::{Agent, Event, Kind, Machine, Source};
use self::slot::{Ghost, Life, Slot, event_of};
use super::payload::{LIMIT_LASTS_MS, LIMIT_RESETS_S};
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
/// Ticks after a session's file was damaged before the screen is held to the oracle: the
/// app finds out on its file scan, once a second, then the label follows.
const DAMAGE_TICKS: u32 = 30;
/// Ticks after an error or limit line is written before the screen is held to the oracle: the
/// app reads transcripts on the file scan that runs once a second.
const TRANSCRIPT_TICKS: u32 = 8;
/// The size, in KiB, of a burst of transcript lines that may outgrow one read (R17 reads
/// the last 2 MiB of a transcript it finds).
const BURST_KB: u32 = 1_000;
/// How close to the plan's reset the oracle stops saying a limit holds: the app compares the
/// reset with its own clock a few ticks after the line is written, and lifts the limit then.
const RESET_SLACK_MS: u64 = 2_000;
/// The states a session that just left may show, whatever events the app still gave it.
const ANY: [State; 6] = [
    State::Working,
    State::Idle,
    State::Blocked,
    State::Done,
    State::Limit,
    State::Error,
];

/// What the run knows about its sessions. It speaks only while the window shows the picture;
/// a window too small shows only a notice.
pub(crate) struct Oracle {
    /// Why the oracle gave up; permanent.
    lost: Option<&'static str>,
    slots: Vec<Slot>,
    ghosts: Vec<Ghost>,
    /// Ticks the whole screen still needs to follow the last steps.
    wait: u32,
    /// Whether a key may have moved the selection.
    moved: bool,
    /// The screen's size.
    size: (u16, u16),
    /// The run's clock: the time of the last tick, which is the time a step is stamped with.
    now: u64,
}

/// When the plan limit in a transcript line lifts, in milliseconds.
fn resets_ms() -> u64 {
    LIMIT_RESETS_S * 1_000
}

impl Oracle {
    /// An oracle for a run on a screen of `size` with no session.
    pub(crate) fn new(size: (u16, u16)) -> Oracle {
        Oracle {
            lost: None,
            slots: (0..SLOTS).map(|_| Slot::new()).collect(),
            ghosts: Vec::new(),
            wait: 0,
            moved: false,
            size,
            now: resets_ms() - LIMIT_LASTS_MS,
        }
    }

    /// Why the oracle can no longer say what the sessions are, in one line; `None` while it can.
    pub(crate) fn lost_because(&self) -> Option<&'static str> {
        self.lost
    }

    /// Gives up for good, for `why`; the first reason stays.
    fn lose(&mut self, why: &'static str) {
        self.lost.get_or_insert(why);
    }

    /// Notes a step about to be carried out.
    pub(crate) fn step(&mut self, step: &Step) {
        let before: Vec<Option<State>> = self.slots.iter().map(Slot::state).collect();
        self.follow(step);
        let default = match step {
            Step::Transcript { .. } => TRANSCRIPT_TICKS,
            _ => HOOK_TICKS,
        };
        for (slot, was) in self.slots.iter_mut().zip(before) {
            let now = slot.state();
            let ticks = std::mem::take(&mut slot.want).max(if now == was { 0 } else { default });
            if ticks > 0 {
                slot.seen.extend(was.into_iter().chain(now));
                slot.came |= was.is_none();
                slot.wait = slot.wait.max(ticks);
            }
        }
    }

    /// The effect of `step` on what the oracle knows.
    fn follow(&mut self, step: &Step) {
        match *step {
            Step::Start { slot, name } => self.start(slot, name),
            Step::Hook { slot, ev } => self.hook(slot, ev),
            Step::Gone { slot, crash } => self.vanish(slot, crash),
            Step::Tear { slot } => {
                if let Some(s) = self.slots.get_mut(usize::from(slot)) {
                    s.torn = true;
                }
            }
            Step::Wait(_)
            | Step::Focus(_)
            | Step::Hooks(_)
            | Step::Jump(_)
            | Step::Dir(DirMode::Normal) => {}
            Step::Dir(_) => self.lose("the state directory could not be written"),
            Step::Press(key) => self.press(key),
            Step::Resize(cols, rows) => {
                self.size = (cols, rows);
                self.wait = self.wait.max(RESIZE_TICKS);
            }
            Step::File { slot, kind } => self.file(slot, kind),
            Step::Transcript { slot, line } => self.transcript(slot, line),
            Step::Stray { .. }
            | Step::Events { .. }
            | Step::Age { .. }
            | Step::Snapshot { .. }
            | Step::Zone(_) => self.reshape(step),
        }
    }

    /// The state the oracle has for the session in `slot`, if it has started and is not gone.
    pub(crate) fn state_of(&self, slot: u8) -> Option<State> {
        self.slots.get(usize::from(slot))?.state()
    }

    /// A session file written by a step: a status, or damage. A damaged file leaves the
    /// session out of the next scan; a good one for a slot with no session brings one back,
    /// with what the app makes of a file and the events queued for it, which is not said.
    fn file(&mut self, slot: u8, kind: FileKind) {
        let now = self.now;
        let Some(s) = self.slots.get_mut(usize::from(slot)) else {
            return self.lose("a session beyond the plain three had its file rewritten");
        };
        match (kind, s.m.as_mut()) {
            (FileKind::Busy | FileKind::Idle, Some(m)) => {
                m.file(kind == FileKind::Idle, now);
            }
            (FileKind::Busy | FileKind::Idle, None) if s.life != Life::Dead => {
                self.lose("a vanished session came back");
            }
            (FileKind::Torn(_) | FileKind::Garbage(_), Some(_)) => {
                self.leave(usize::from(slot), DAMAGE_TICKS);
            }
            _ => {}
        }
    }

    /// The session in `slot` leaves the app, but may stay on the screen for `ticks`.
    fn leave(&mut self, slot: usize, ticks: u32) {
        let s = &mut self.slots[slot];
        if let Some(m) = s.m.take() {
            let inherits = m.rate_pending() || m.state == State::Limit;
            self.ghosts.push(Ghost {
                slot,
                name: s.name,
                ticks,
                inherits,
            });
        }
    }

    /// A transcript line came for `slot`.
    fn transcript(&mut self, slot: u8, line: Line) {
        let now = self.now;
        if matches!(line, Line::TurnEnd | Line::NoQuota | Line::Model(3)) {
            return self.lose("a transcript line the state machine may read as a turn's end");
        }
        let Some(s) = self.slots.get_mut(usize::from(slot)) else {
            if matches!(line, Line::Error | Line::Limit) {
                self.lose("a transcript line came for a session that is not there");
            }
            return;
        };
        match line {
            Line::Torn(_) => {
                s.glued = true;
                return;
            }
            Line::Garbage(_) => {
                s.glued = false;
                return;
            }
            _ => {}
        }
        let glued = std::mem::take(&mut s.glued);
        let Some(m) = s.m.as_mut() else {
            if matches!(line, Line::Error | Line::Limit) {
                self.lose("a transcript line came for a session that is not there");
            }
            return;
        };
        if matches!(line, Line::Error | Line::Limit | Line::User) {
            s.unread = TRANSCRIPT_TICKS;
        }
        // A burst that outgrows what the app reads at once may hide a line it has not read.
        if matches!(line, Line::Huge(kb) if kb >= BURST_KB) && s.unread > 0 {
            return self.lose("a transcript burst may have hidden a line not yet read");
        }
        let result = match line {
            Line::Error | Line::Limit | Line::User if glued => {
                Err("a torn transcript line swallowed the next one")
            }
            Line::Error => m.error_line(now),
            Line::Limit => m.limit_line(now, now, resets_ms()),
            Line::User => m.user_line(now),
            Line::Tool | Line::Huge(_) if !glued => m.reply_line(now),
            _ => Ok(()),
        };
        if matches!(line, Line::Error | Line::Limit) {
            s.want = TRANSCRIPT_TICKS;
        }
        if let Err(why) = result {
            self.lose(why);
        }
    }

    /// The session in `slot` is removed or its process dies.
    fn vanish(&mut self, slot: u8, crash: bool) {
        let Some(s) = self.slots.get_mut(usize::from(slot)) else {
            return self.lose("a session beyond the plain three vanished");
        };
        if crash {
            s.life = Life::Dead;
        }
        self.leave(usize::from(slot), VANISH_TICKS);
    }

    /// A session starts in `slot` under `name`, or restarts there.
    fn start(&mut self, slot: u8, name: u8) {
        let now = self.now;
        let taken = self
            .slots
            .iter()
            .enumerate()
            .any(|(i, s)| i != usize::from(slot) && s.m.is_some() && s.name == name);
        let plain = usize::from(name) < SLOTS;
        let inherits = self
            .ghosts
            .iter()
            .any(|g| g.slot == usize::from(slot) && g.inherits);
        let Some(s) = self.slots.get_mut(usize::from(slot)) else {
            return self.lose("a session started beyond the plain three");
        };
        if !plain {
            return self.lose("a session has a name the labels cannot be matched to");
        }
        if taken {
            return self.lose("two sessions share a name");
        }
        // The start event is lost on a torn line; the session file still says idle, which only
        // matches what a session that had no earlier state shows.
        let lost = std::mem::take(&mut s.torn) && s.m.is_some();
        let limited = s.m.as_ref().is_some_and(|m| m.state == State::Limit);
        let renamed = s.m.is_some() && s.name != name;
        let old = s.name;
        s.life = Life::Started;
        s.name = name;
        s.want = START_TICKS;
        let fresh = s.m.is_none();
        let m = s.m.get_or_insert_with(Machine::fresh);
        m.file(true, now.saturating_sub(5_000));
        if !lost && !limited {
            m.apply(Event {
                ts: now,
                agent: Agent::Main,
                kind: Kind::Start(Source::Startup),
            });
        }
        if renamed {
            self.ghosts.push(Ghost {
                slot: usize::from(slot),
                name: old,
                ticks: START_TICKS,
                inherits: false,
            });
        }
        self.ghosts
            .retain(|g| g.slot != usize::from(slot) || g.name != name);
        if limited {
            self.lose("a limited session restarted");
        } else if lost {
            self.lose("a restart's event was lost to a torn line");
        } else if fresh && inherits {
            self.lose("a restarted session may keep a rate limit's wait");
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

    /// The effect of `ev` on the session in `slot`. An event for a session that is not there
    /// waits in the app's queue and is replayed when the session comes, but a start resets
    /// everything it could have changed, bar a rate limit's wait.
    fn hook(&mut self, slot: u8, ev: Ev) {
        let now = self.now;
        let torn = self.slots.get(usize::from(slot)).is_some_and(|s| s.torn);
        if matches!(ev, Ev::Junk(_) | Ev::Hostile(_)) {
            // Whether a hostile shape is written at all differs, and so does whether it ends a
            // tear.
            if torn && matches!(ev, Ev::Hostile(_)) {
                self.lose("a hostile payload followed a torn line");
            }
            return;
        }
        let Some(s) = self.slots.get_mut(usize::from(slot)) else {
            return self.lose("an event came for a session that is not there");
        };
        // Hooks write the session file busy when a prompt is submitted.
        let rewrites = ev == Ev::Prompt && s.life != Life::Never;
        let Some(m) = s.m.as_mut() else {
            s.torn = false;
            if ev == Ev::FailRate {
                self.lose("a rate limit came for a session that is not there");
            } else if rewrites && s.life != Life::Dead {
                self.lose("a vanished session came back");
            }
            return;
        };
        if rewrites {
            m.file(false, now);
        }
        if std::mem::take(&mut s.torn) {
            return;
        }
        let (agent, kind) = event_of(s, ev);
        let m = s.m.as_mut().expect("the session is there");
        if m.state == State::Limit && kind != Kind::Nop {
            return self.lose(if matches!(kind, Kind::Start(_)) {
                "a limited session restarted"
            } else {
                "an event came for a session held by its plan limit"
            });
        }
        m.apply(Event {
            ts: now,
            agent,
            kind,
        });
        if m.raced() {
            self.lose("an event raced a transcript line the app had not read yet");
        }
    }

    /// One tick has passed, at `now`. Says whether a session entered an attention state by
    /// itself, as a rate limit's minute ends in an error.
    pub(crate) fn tick(&mut self, now: u64) -> bool {
        self.now = now;
        self.wait = self.wait.saturating_sub(1);
        for g in &mut self.ghosts {
            g.ticks = g.ticks.saturating_sub(1);
        }
        self.ghosts.retain(|g| g.ticks > 0);
        let mut entered = false;
        let mut why = None;
        for s in &mut self.slots {
            s.wait = s.wait.saturating_sub(1);
            s.unread = s.unread.saturating_sub(1);
            if s.wait == 0 {
                s.seen.clear();
                s.came = false;
            }
            let Some(m) = s.m.as_mut() else { continue };
            let was = m.state;
            let mut soon = m.clone();
            if let Err(w) = m.tick(now) {
                why = Some(w);
            }
            // The app may act a poll before or after the oracle's clock says it must.
            if soon.tick(now + 2 * TICK_MS).is_ok() && soon.state != m.state {
                s.seen.extend([m.state, soon.state]);
                s.wait = s.wait.max(HOOK_TICKS);
            }
            if m.state != was {
                s.seen.extend([was, m.state]);
                s.wait = s.wait.max(HOOK_TICKS);
                entered |= matches!(
                    m.state,
                    State::Blocked | State::Done | State::Error | State::Limit
                );
            }
        }
        if let Some(why) = why {
            self.lose(why);
        }
        entered
    }

    /// The sessions as the model must have them, with what the screen may show while it
    /// catches up; `None` when the run cannot say.
    pub(crate) fn known(&self) -> Option<Vec<Known>> {
        let fits = fit(self.size.0, self.size.1, Caps::default()) != Fit::TooSmall;
        if self.lost.is_some() || !fits {
            return None;
        }
        let mut out = Vec::new();
        for (i, s) in self.slots.iter().enumerate() {
            let Some(m) = &s.m else { continue };
            let moving = s.wait > 0;
            let shared = self
                .ghosts
                .iter()
                .any(|g| g.slot != i && NAMES[usize::from(g.name)] == NAMES[usize::from(s.name)]);
            let mut also: Vec<State> = if moving {
                s.seen.iter().copied().filter(|x| *x != m.state).collect()
            } else {
                Vec::new()
            };
            also.sort_by_key(|x| *x as u8);
            also.dedup();
            out.push(Known {
                name: NAMES[usize::from(s.name)].to_string(),
                state: m.state,
                selected: false,
                also,
                settled: !moving && self.wait == 0 && !shared,
                maybe: moving && s.came,
            });
        }
        for g in &self.ghosts {
            out.push(Known {
                name: NAMES[usize::from(g.name)].to_string(),
                state: State::Idle,
                selected: false,
                also: ANY.iter().copied().filter(|x| *x != State::Idle).collect(),
                settled: false,
                maybe: true,
            });
        }
        if out.is_empty() {
            return None;
        }
        if let [only] = out.as_mut_slice()
            && !self.moved
            && !only.maybe
        {
            only.selected = true;
        }
        Some(out)
    }
}

#[cfg(test)]
mod files_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_machine;
