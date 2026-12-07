//! What the oracle says about the terminal's own steps: keys, raw bytes, resize storms and the
//! capabilities that decide which picture is drawn.
//!
//! Must not know: files, the app or the screen.

use ccworld::ui::compose::{Fit, fit};
use ccworld_term::Caps;

use super::slot::FIND_TICKS;
use super::{Oracle, READS_TICKS, RESIZE_TICKS, SAIL_TICKS};

impl Oracle {
    /// The terminal supports `caps`.
    pub(crate) fn set_caps(&mut self, caps: Caps) {
        self.caps = caps;
    }

    /// A storm of resizes leaves the screen at its last size.
    pub(super) fn storm(&mut self, sizes: &[(u16, u16)]) {
        if let Some(&size) = sizes.last() {
            self.resize(size);
        }
    }

    /// One tick has passed: each session there has been drawn a tick longer if the window fits
    /// the picture and the app has surely found it; a session that is not there starts again.
    pub(super) fn count_drawn(&mut self) {
        let draws = fit(self.size.0, self.size.1, self.caps) != Fit::TooSmall;
        for s in &mut self.slots {
            if s.m.is_none() {
                s.drawn = 0;
                s.found = 0;
            } else if s.found < FIND_TICKS {
                s.found += 1;
            } else if draws {
                s.drawn = (s.drawn + 1).min(SAIL_TICKS);
            }
        }
    }

    /// The screen is now `size`. A window that grows out of one too small draws its first
    /// picture then: the sessions never drawn before sail in, and have no label until they have.
    pub(super) fn resize(&mut self, size: (u16, u16)) {
        let was = fit(self.size.0, self.size.1, self.caps);
        self.size = size;
        self.wait = self.wait.max(RESIZE_TICKS);
        if was == Fit::TooSmall && fit(size.0, size.1, self.caps) != Fit::TooSmall {
            for s in self.slots.iter_mut().filter(|s| s.m.is_some()) {
                s.want = s.want.max(SAIL_TICKS - s.drawn);
            }
        }
    }

    /// Raw bytes may decode to any keys, so the selection is unknown; a byte that can be a key of
    /// a dialog, or the click of a notice, ends the oracle's say like the key itself does.
    pub(super) fn bytes(&mut self, bytes: &[u8]) {
        self.moved = true;
        self.bytes_may_press(bytes);
        // The terminal hands over a string of more than one byte in up to six reads, each maybe
        // after an empty poll, while a key step is handed over at once.
        if bytes.len() > 1 {
            self.reading = READS_TICKS;
        }
        if bytes.windows(4).any(|w| w == b"]99;") {
            self.lose("raw bytes may have pressed a dialog key or clicked a notice");
        }
    }
}
