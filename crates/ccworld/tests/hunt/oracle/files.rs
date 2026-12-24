//! What the oracle does when a session's file is written or its session leaves the app: a
//! status, damage, a vanished process. A damaged or vanished session may stay on the screen
//! for a while, as a ghost.
//!
//! Must not know: the app or the screen.

use super::slot::{Ghost, Life};
use super::{DAMAGE_TICKS, Oracle, TRANSCRIPT_TICKS};
use crate::rules::State;
use crate::steps::FileKind;

impl Oracle {
    /// A session file written by a step: a status, or damage. A damaged file leaves the
    /// session out of the next scan; a good one for a slot with no session brings one back,
    /// with what the app makes of a file and the events queued for it, which is not said.
    pub(super) fn file(&mut self, slot: u8, kind: FileKind) {
        let now = self.now;
        let Some(s) = self.slots.get_mut(usize::from(slot)) else {
            return self.lose("a session beyond the sixteen had its file rewritten");
        };
        match (kind, s.m.as_mut()) {
            (FileKind::Busy, Some(m)) if m.stop_unread(now) => {
                self.lose("a busy status came before the app had read a finished turn's file");
            }
            (FileKind::Busy | FileKind::Idle, Some(m)) => {
                // The app reads the file a scan later, and may show the ended turn till then.
                if kind == FileKind::Busy && m.is_ended() {
                    s.want = TRANSCRIPT_TICKS;
                    s.seen.push(State::Ended);
                }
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
    pub(super) fn leave(&mut self, slot: usize, ticks: u32) {
        let s = &mut self.slots[slot];
        let states = s.shown();
        s.forget_limit_race();
        if let Some(m) = s.m.take() {
            let inherits = m.rate_pending() || m.state == State::Limit;
            self.ghosts.push(Ghost {
                slot,
                name: s.name,
                ticks,
                inherits,
                states,
            });
            self.ended(slot, ticks);
        }
    }
}
