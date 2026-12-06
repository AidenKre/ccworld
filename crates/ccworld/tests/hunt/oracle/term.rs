//! What the oracle says about the terminal's own steps: keys, raw bytes, resize storms and the
//! capabilities that decide which picture is drawn.
//!
//! Must not know: files, the app or the screen.

use ccworld_term::Caps;

use super::{Oracle, READS_TICKS, RESIZE_TICKS};

impl Oracle {
    /// The terminal supports `caps`.
    pub(crate) fn set_caps(&mut self, caps: Caps) {
        self.caps = caps;
    }

    /// A storm of resizes leaves the screen at its last size.
    pub(super) fn storm(&mut self, sizes: &[(u16, u16)]) {
        if let Some(&size) = sizes.last() {
            self.size = size;
            self.wait = self.wait.max(RESIZE_TICKS);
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
