//! What the oracle says about the terminal's own steps: keys, raw bytes, resize storms and the
//! capabilities that decide which picture is drawn.
//!
//! Must not know: files, the app or the screen.

use ccworld_term::{Caps, Key};

use super::{Oracle, RESIZE_TICKS};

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
        let dialog = bytes.iter().any(|b| b"qrs\r\n\x03".contains(b));
        if dialog || bytes.windows(4).any(|w| w == b"]99;") {
            self.lose("raw bytes may have pressed a dialog key or clicked a notice");
        }
    }

    /// A key that moves the selection leaves it unknown. The keys that open the rename prompt or
    /// the settings, quit, or go to a window may change what is shown or what the app is
    /// given; the rest do nothing while no prompt is open.
    pub(super) fn press(&mut self, key: Key) {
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
}
