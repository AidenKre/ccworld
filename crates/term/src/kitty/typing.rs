//! The terminal's modes for typing into another window: asked for when typing starts and given
//! back when it ends. `tty::LEAVE` gives them back on every way out.
//!
//! Must not know: what the keys are used for.

use crate::tty::outbox::Outbox;
use crate::tty::{TYPING_OFF, TYPING_ON};

/// What is wanted of the terminal, and what it was told.
#[derive(Default)]
pub(super) struct Modes {
    wanted: bool,
    told: bool,
}

impl Modes {
    /// Turns the modes on or off.
    pub(super) fn set(&mut self, out: &mut Outbox, on: bool) {
        self.wanted = on;
        self.sync(out);
    }

    /// Tells the terminal what it has not yet taken: one that is not reading is told at a
    /// later call.
    pub(super) fn sync(&mut self, out: &mut Outbox) {
        if self.wanted == self.told {
            return;
        }
        let mut bytes = if self.wanted { TYPING_ON } else { TYPING_OFF }.to_vec();
        if out.post(&mut bytes).is_ok() {
            self.told = self.wanted;
        }
    }
}
