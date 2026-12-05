//! What the oracle says about the steps that reshape the files around a session: stray
//! session files, event files, file ages, snapshots and the `date` command.
//!
//! Must not know: files, the app or the screen.

use super::Oracle;
use crate::steps::{EvShape, Step};

impl Oracle {
    /// Notes one of the steps that reshape files. A stray the app may take for a session, a
    /// rotated or removed event file and an aged live session end the oracle; a whole line or
    /// damaged bytes end the line a tear left open; the rest change nothing it knows.
    pub(super) fn reshape(&mut self, step: &Step) {
        match step {
            Step::Stray { shape, .. } if shape.may_show() => {
                self.lose("a stray session file may be taken for a session");
            }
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
