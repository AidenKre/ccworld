//! What arrives on the input channel, turned into the inputs `poll_input` returns: bytes go
//! through the decoder, and the answer to a remote call is passed on as it is.
//!
//! Must not know: the app's types, or how anything is drawn.

use super::{IDLE, Incoming, Kitty};
use crate::Input;

impl Kitty {
    /// Decodes `msg` into `pending`. Cursor reports go to `reports`, or are dropped without it.
    pub(super) fn take(&mut self, msg: Incoming, mut reports: Option<&mut Vec<u16>>) {
        match msg {
            Incoming::Bytes(bytes, read) => {
                // A pause this long before the read ends whatever is pending, even when the
                // chunk sat queued through a slow tick, so a lone Escape is not joined to the
                // next key.
                if read.saturating_duration_since(self.last_bytes) >= IDLE {
                    let inputs = self.decoder.flush();
                    self.keep(inputs, reports.as_deref_mut());
                }
                self.last_bytes = read;
                let inputs = self.decoder.feed(&bytes);
                self.images.note(&self.decoder);
                self.keep(inputs, reports);
            }
            Incoming::Reply(input) => self.pending.push_back(input),
        }
    }

    /// Moves decoded `inputs` into `pending`, noting resizes on the way.
    pub(super) fn keep(&mut self, inputs: Vec<Input>, mut reports: Option<&mut Vec<u16>>) {
        for input in inputs {
            match input {
                Input::CursorReport { col, .. } => {
                    if let Some(reports) = reports.as_deref_mut() {
                        reports.push(col);
                    }
                }
                Input::Resize { cols, rows } => {
                    self.size = (cols, rows);
                    // Kitty blanks or crops the screen on a size change, even one that
                    // comes back to the old size, so the next frame must repaint it all.
                    self.prev = None;
                    self.pending.push_back(input);
                }
                _ => self.pending.push_back(input),
            }
        }
    }
}
