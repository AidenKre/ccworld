//! What the oracle says about the steps that reshape the files around a session: stray
//! session files, event files, file ages, snapshots and the `date` command.
//!
//! Must not know: files, the app or the screen.

use super::names::STRAY_NAME;
use super::slot::{FIND_TICKS, Ghost};
use super::{DAMAGE_TICKS, Oracle, SLOTS, START_TICKS};
use crate::rules::State;
use crate::steps::{EvShape, Step, Stray as Shape};

impl Oracle {
    /// Stray file `n` of `shape` replaces what was there. A whole file of a live process makes a
    /// ship the app finds on its next scan, idle at anchor; any other shape leaves the app with
    /// no session from it, and a ship that was there goes, bar one whose file turned unreadable:
    /// the app's last good read of it stands in while the reads fail. A file that claims a
    /// slot's session id may take its place, which is not said.
    fn stray(&mut self, n: usize, shape: Shape) {
        let was = self.strays.get(n).is_some_and(|s| s.there);
        let read = self
            .strays
            .get(n)
            .is_some_and(|s| START_TICKS.saturating_sub(s.wait) >= FIND_TICKS);
        let now = match shape {
            Shape::Exact | Shape::Link | Shape::Early10 => true,
            Shape::Twin => return self.lose("a stray file claims a slot's session id"),
            Shape::Locked if was && !read => {
                return self.lose("a stray file turned unreadable before the app surely read it");
            }
            Shape::Locked => was,
            _ => false,
        };
        let Some(s) = self.strays.get_mut(n) else {
            return;
        };
        s.there = now;
        match (was, now) {
            (false, true) => s.wait = START_TICKS,
            (true, false) => {
                s.wait = 0;
                self.ended(SLOTS + n, DAMAGE_TICKS);
                self.ghosts.push(Ghost {
                    slot: SLOTS + n,
                    name: STRAY_NAME + u8::try_from(n).unwrap_or(0),
                    ticks: DAMAGE_TICKS,
                    inherits: false,
                    states: vec![State::Idle],
                });
            }
            _ => {}
        }
    }

    /// Notes one of the other steps that reshape files. A rotated or removed event file and an
    /// aged live session end the oracle; a whole line or damaged bytes end the line a tear left
    /// open; the rest change nothing it knows.
    pub(super) fn reshape(&mut self, step: &Step) {
        match step {
            Step::Stray { n, shape } => self.stray(usize::from(*n), *shape),
            Step::Events {
                shape: EvShape::Rotate | EvShape::Delete,
                ..
            } => self.lose("an event file was rotated or removed"),
            Step::Events { slot, .. } => {
                if let Some(s) = self.slots.get_mut(usize::from(*slot)) {
                    s.torn = false;
                }
            }
            Step::Age { slot, .. } if self.state_of(*slot).is_some() => {
                self.lose("a live session's event file was made older");
            }
            _ => {}
        }
    }
}
