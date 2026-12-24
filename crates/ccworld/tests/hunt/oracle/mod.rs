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

mod files;
mod ice;
mod machine;
mod names;
mod overlay;
mod reshape;
mod restart;
mod slot;
mod term;
mod transcript;
mod view;

use ccworld::app::run::TICK_MS;
use ccworld_term::Key;

use self::machine::{Agent, Event, Kind, Machine, Source};
use self::overlay::{Prefs, Screen};
use self::slot::{Ghost, Life, Slot, StrayShip, event_of, just_left};
use super::payload::{LIMIT_LASTS_MS, LIMIT_RESETS_S};
use super::steps::{DirMode, Ev, Fault, FileKind, FocusMode, Line, STRAYS, Step};
use crate::rules::{Known, State};

/// Sessions the oracle follows, by slot.
const SLOTS: usize = 16;
/// Berths at the pier for sessions that wait on the person (R31).
const BERTHS: usize = 8;
/// Ticks after a session starts before the screen is held to the oracle: the app finds its
/// file on a scan that runs once a second, then the ship sails in, and a ship less than half
/// in the picture has no label.
const START_TICKS: u32 = 27;
/// Ticks after a hook event before the screen is held to the oracle.
const HOOK_TICKS: u32 = 2;
/// Ticks after a resize before the screen is held to the oracle.
const RESIZE_TICKS: u32 = 1;
/// Ticks a ship needs to sail in from the side once it is first drawn, which a window too small
/// for the picture holds back: six were needed with six ships, so eight.
const SAIL_TICKS: u32 = 8;
/// Ticks over which the reads of one split byte string may still come in: six reads, each maybe
/// after an empty poll.
const READS_TICKS: u32 = 12;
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
const ANY: [State; 7] = [
    State::Working,
    State::Ended,
    State::Idle,
    State::Blocked,
    State::Done,
    State::Limit,
    State::Error,
];

/// What the run knows about its sessions. It speaks only while the window shows the coarse
/// picture; a window too small shows only a notice.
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
    /// The stray session files that make a ship: ticks the screen still needs, and whether the
    /// ship is there.
    strays: [StrayShip; STRAYS],
    /// The dialog open, or `None` when the oracle can no longer say.
    screen: Option<Screen>,
    /// The settings the person has chosen.
    prefs: Prefs,
    /// Ticks the terminal may still be handing over the reads of a split byte string, during which
    /// a key pressed after it may reach the app first.
    reading: u32,
    /// The plan usage the snapshot files hold and the ice last shown.
    ice: ice::Ice,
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
            strays: [StrayShip::default(); STRAYS],
            screen: Some(Screen::Map),
            prefs: Prefs::new(),
            reading: 0,
            ice: ice::Ice::default(),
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
            if now != was {
                slot.since = self.now;
            }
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
            Step::Fault(Fault::Focus(FocusMode::Own)) => {
                self.lose("a focus answer may have anchored a finished ship");
            }
            Step::Wait(_)
            | Step::Focus(_)
            | Step::Hooks(_)
            | Step::Jump(_)
            | Step::Dir(DirMode::Normal)
            | Step::Fault(_) => {}
            Step::Bytes { ref bytes, .. } => self.bytes(bytes),
            Step::Storm(ref sizes) => self.storm(sizes),
            Step::FocusSession(_) => self.lose("a click on a notice may have switched windows"),
            Step::Dir(_) => self.lose("the state directory could not be written"),
            Step::Press(key) => self.press(key),
            Step::Resize(cols, rows) => self.resize((cols, rows)),
            Step::File { slot, kind } => self.file(slot, kind),
            Step::Transcript { slot, line } => self.transcript_line(slot, line),
            Step::Snapshot { slot, ref text } => self.ice.write(slot, text),
            Step::Stray { .. } | Step::Events { .. } | Step::Age { .. } | Step::Zone(_) => {
                self.reshape(step);
            }
            Step::Restart => self.restart(),
            Step::Clear { slot } => self.clear(slot),
        }
    }

    /// The state the oracle has for the session in `slot`, if it has started and is not gone.
    pub(crate) fn state_of(&self, slot: u8) -> Option<State> {
        self.slots.get(usize::from(slot))?.state()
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
        let behind = s.note_line(now);
        let before = matches!(line, Line::Limit).then(|| s.m.clone()).flatten();
        if let Line::Torn(_) | Line::Garbage(_) = line {
            s.glued = matches!(line, Line::Torn(_));
            return;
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
        if matches!(line, Line::Tool | Line::Huge(_)) && m.stop_unread(now) {
            return self.lose("a line came before the app had read a finished turn's file");
        }
        let result = match line {
            Line::Error | Line::Limit | Line::User if glued => {
                Err("a torn transcript line swallowed the next one")
            }
            Line::Error | Line::Limit if behind => {
                Err("a transcript line was stamped before an earlier line")
            }
            Line::Error => m.error_line(now),
            Line::Limit => m.limit_line(now, now, resets_ms()),
            Line::User => m.user_line(now),
            Line::Tool | Line::Huge(_) if !glued => m.reply_line(now),
            Line::Model(_) if !glued => {
                m.replied(now);
                Ok(())
            }
            _ => Ok(()),
        };
        if matches!(line, Line::Error | Line::Limit) {
            s.want = TRANSCRIPT_TICKS;
        }
        s.limit_line_written(line, before);
        if let Err(why) = result {
            self.lose(why);
        }
    }

    /// The session in `slot` is removed or its process dies.
    fn vanish(&mut self, slot: u8, crash: bool) {
        let Some(s) = self.slots.get_mut(usize::from(slot)) else {
            return self.lose("a session beyond the sixteen vanished");
        };
        if crash {
            s.life = Life::Dead;
        }
        self.leave(usize::from(slot), VANISH_TICKS);
    }

    /// A session starts in `slot` under `name`, or restarts there.
    fn start(&mut self, slot: u8, name: u8) {
        let now = self.now;
        let inherits = self
            .ghosts
            .iter()
            .any(|g| g.slot == usize::from(slot) && g.inherits);
        // A ship of the same name still on the screen is the old session's, in any state it was
        // shown in, until the app next looks at the files.
        let returning: Vec<State> = self
            .ghosts
            .iter()
            .filter(|g| g.slot == usize::from(slot) && g.name == name)
            .flat_map(|g| g.states.clone())
            .collect();
        let Some(s) = self.slots.get_mut(usize::from(slot)) else {
            return self.lose("a session started beyond the sixteen");
        };
        if names::stem(name).is_none() {
            return self.lose("a session has a name the labels cannot be matched to");
        }
        // The app finds a crash or a removed file only on its next probe or scan, so until then it
        // still holds the session that left, and a start lost to the tear leaves that one as it was.
        if s.torn && s.m.is_none() && just_left(&self.ghosts, usize::from(slot)) {
            return self.lose("a restart's event was lost to a torn line");
        }
        // An event queued for the session replays after its start only if the clock stepped back
        // between them: the event is then stamped after the start, and R12 orders events by
        // (ts, append), so the app applies it to the new session. The model does not follow that
        // replay.
        let queued = std::mem::take(&mut s.queued);
        if queued > now {
            return self.lose("an event queued before the clock stepped back is replayed (R12 order) onto the start; not modelled");
        }
        // The start event is lost on a torn line; the session file still says idle, which only
        // matches what a session that had no earlier state shows.
        let torn = std::mem::take(&mut s.torn);
        // Events queued before the session was there are read once it is, and it is the start
        // event that would have closed what they opened; with it lost they stand.
        if torn && s.m.is_none() && queued > 0 {
            return self.lose(
                "an event queued before the start is read after a start lost to a torn line",
            );
        }
        let lost = torn && s.m.is_some();
        let renamed = s.m.is_some() && s.name != name;
        // A session that starts again in another working directory has another transcript, which
        // may not hold the limit line.
        let moved = renamed && s.m.as_ref().is_some_and(Machine::held);
        let old = s.name;
        let old_states = s.shown();
        s.seen.extend(returning);
        s.life = Life::Started;
        s.name = name;
        s.want = START_TICKS;
        let fresh = s.m.is_none();
        let m = s.m.get_or_insert_with(Machine::fresh);
        m.file(true, now.saturating_sub(5_000));
        if !lost {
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
                states: old_states,
            });
        }
        self.ghosts
            .retain(|g| g.slot != usize::from(slot) || g.name != name);
        if moved {
            self.lose("a limited session restarted in another working directory");
        } else if lost {
            self.lose("a restart's event was lost to a torn line");
        } else if fresh && inherits {
            self.lose("a restarted session may keep a rate limit's wait");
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
            s.queued = s.queued.max(now);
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
        if ev == Ev::Stop && m.stop_file(now) {
            s.want = TRANSCRIPT_TICKS;
            s.seen.push(State::Working);
        }
        if std::mem::take(&mut s.torn) {
            return;
        }
        let (agent, kind) = event_of(s, ev);
        let event = Event {
            ts: now,
            agent,
            kind,
        };
        s.races_limit_line(event);
        let m = s.m.as_mut().expect("the session is there");
        // The state table (R12) answers every other event on a limited session plainly; only a
        // rate limit's minute, which R14 does not say how a held session spends, is not said.
        if m.state == State::Limit && kind == Kind::FailRate {
            return self.lose("a rate limit came for a session held by its plan limit");
        }
        // R14 names a newer line in the main transcript, and a subagent's prompt writes none.
        if m.rate_pending() && agent != Agent::Main && matches!(kind, Kind::Block(_)) {
            return self
                .lose("R14 does not say whether a subagent's prompt ends a rate limit's minute");
        }
        if m.stop_unread(now) && kind == Kind::FailRate {
            return self.lose("a rate limit came before the app had read a finished turn's file");
        }
        if m.sub_result_races_error_line(event) {
            return self.lose("R16: a subagent's result read with an error line leaves the error, read after it clears it; which came first is not said");
        }
        m.apply(event);
        if m.raced() {
            self.lose("an event raced a transcript line the app had not read yet");
        }
    }

    /// One tick has passed, at `now`. Says whether a session entered an attention state by
    /// itself, as a rate limit's minute ends in an error.
    pub(crate) fn tick(&mut self, now: u64) -> bool {
        self.now = now;
        self.age_screen();
        self.wait = self.wait.saturating_sub(1);
        for g in &mut self.ghosts {
            g.ticks = g.ticks.saturating_sub(1);
        }
        self.ghosts.retain(|g| g.ticks > 0);
        for s in &mut self.strays {
            s.wait = s.wait.saturating_sub(1);
        }
        let mut entered = false;
        let mut why = None;
        self.count_drawn();
        for s in &mut self.slots {
            s.wait = s.wait.saturating_sub(1);
            s.age_lines();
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
                s.since = now;
                s.seen.extend([was, m.state]);
                s.wait = s.wait.max(HOOK_TICKS);
                entered |= m.state.is_event();
            }
        }
        self.count_capped();
        if let Some(why) = why {
            self.lose(why);
        }
        entered
    }
}

#[cfg(test)]
mod files_tests;
#[cfg(test)]
mod ice_tests;
#[cfg(test)]
mod limit_tests;
#[cfg(test)]
mod names_tests;
#[cfg(test)]
mod overlay_tests;
#[cfg(test)]
mod rate_tests;
#[cfg(test)]
mod term_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_machine;
