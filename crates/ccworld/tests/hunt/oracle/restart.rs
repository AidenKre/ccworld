//! What the oracle says about the two steps that start a session over: ccworld restarting
//! (R17: it replays the event files and transcripts and finds each session as it was) and
//! Claude Code's `/clear` (the process stays, its session gets a new id and a fresh start).
//!
//! Must not know: files, the app or the screen.

use super::machine::{Agent, Event, Kind, Machine, Source};
use super::overlay::Screen;
use super::slot::Life;
use super::{Oracle, START_TICKS};
use crate::rules::State;

/// How old a finished turn may be at a restart and still wait for the person (R17), in
/// milliseconds.
const REPLAYED_DONE_MS: u64 = 30 * 60 * 1_000;

impl Oracle {
    /// ccworld stops and starts again over the same files. Every session is found as it was,
    /// bar a turn finished more than half an hour before, which is at anchor; the sea is new, so
    /// each ship sails in again and no dialog is open.
    pub(super) fn restart(&mut self) {
        let now = self.now;
        let mut why = None;
        for s in &mut self.slots {
            if s.queued > 0 {
                why = Some("events queued for a session that was not there are read again");
            }
            s.forget_limit_race();
            let Some(m) = s.m.as_mut() else { continue };
            if m.unordered() {
                why = Some("events stamped out of order are replayed in stamp order (R12)");
            }
            if m.rate_pending() {
                why = Some("a rate limit's minute ran when ccworld restarted");
            }
            if m.state == State::Done && now.saturating_sub(s.since) > REPLAYED_DONE_MS {
                m.rest();
                s.since = now;
            }
            s.want = START_TICKS;
            s.came = true;
            s.seen.push(m.state);
        }
        if let Some(why) = why {
            self.lose(why);
        }
        for s in self.strays.iter_mut().filter(|s| s.there) {
            s.wait = START_TICKS;
        }
        self.ghosts.clear();
        self.wait = self.wait.max(START_TICKS);
        self.moved = false;
        self.reading = 0;
        self.ice.forget();
        if self.screen.is_some() {
            self.screen = Some(Screen::Map);
        }
    }

    /// `/clear` in `slot`: the old session ends and a new one with another id starts in the same
    /// process, under the same name. A transcript, branch or limit of the old one is not the new
    /// one's; the new one rests (R12: a session start of any source but a compaction).
    pub(super) fn clear(&mut self, slot: u8) {
        let now = self.now;
        let Some(s) = self.slots.get_mut(usize::from(slot)) else {
            return self.lose("a session beyond the sixteen was cleared");
        };
        match (s.life, s.m.is_some()) {
            // Nothing was started there, or its process is dead, so a new file for it makes no ship.
            (Life::Never | Life::Dead, _) => return,
            (Life::Started, false) => return self.lose("a vanished session came back"),
            (Life::Started, true) => {}
        }
        let mut fresh = Machine::fresh();
        fresh.file(true, now.saturating_sub(5_000));
        fresh.apply(Event {
            ts: now,
            agent: Agent::Main,
            kind: Kind::Start(Source::Fresh),
        });
        s.m = Some(fresh);
        s.torn = false;
        s.glued = false;
        s.lines = 0;
        s.unread = 0;
        s.forget_limit_race();
        s.want = START_TICKS;
        s.came = true;
    }
}
