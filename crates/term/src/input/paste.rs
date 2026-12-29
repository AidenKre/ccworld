//! A bracketed paste, read up to its end marker: as the app's text fields want it, or whole,
//! as another window is to get it.
//!
//! Must not know: keys, or what the text is for.

use super::{ESC, utf8_len};
use crate::Input;
use crate::porthole::{MAX_PASTE, Typed};

/// The sequence that ends a bracketed paste.
const PASTE_END: &[u8] = b"\x1b[201~";

/// The most bytes of one bracketed paste read while waiting for its end marker. This is only the
/// way out when the end marker never arrives (a terminal that died mid-paste, a lost byte): past
/// it decoding resumes, nothing of that paste is given, and its tail would otherwise arrive as
/// keys. A megabyte is far more than anyone pastes into a TUI by hand.
pub(super) const PASTE_LIMIT: usize = 1 << 20;

/// The most characters of one paste that `Input::Paste` carries. The longest text field of the
/// app holds 24 cells; the rest of a longer paste is read to its end marker and dropped, so
/// a paste of any size never holds more than a few hundred bytes.
pub const PASTE_KEEP: usize = 256;

/// A bracketed paste being read up to its end marker.
#[derive(Debug, Default)]
pub(super) struct Paste {
    /// How many bytes of `PASTE_END` the last bytes read matched; those after the first are
    /// held back until the marker is whole or the match fails.
    matched: usize,
    /// Bytes read so far.
    seen: usize,
    /// The printable characters kept, at most `PASTE_KEEP`.
    text: String,
    /// How many characters `text` holds.
    kept: usize,
    /// The start of a UTF-8 character that has not fully arrived.
    partial: Vec<u8>,
    /// The end marker came, as opposed to the limit.
    ended: bool,
    /// Every character is kept, newlines and tabs included, up to [`MAX_PASTE`] bytes.
    whole: bool,
    /// A whole paste went over [`MAX_PASTE`].
    over: bool,
}

impl Paste {
    /// A paste that has not arrived yet; `whole` keeps it as another window is to get it.
    pub(super) fn new(whole: bool) -> Paste {
        Paste {
            whole,
            ..Paste::default()
        }
    }

    /// How many of `bytes` belong to the paste (its end marker included), or `None` if all of
    /// them do and the end has not come.
    pub(super) fn advance(&mut self, bytes: &[u8]) -> Option<usize> {
        for (i, &b) in bytes.iter().enumerate() {
            if PASTE_END.get(self.matched) == Some(&b) {
                self.matched += 1;
                if self.matched == PASTE_END.len() {
                    self.ended = true;
                    return Some(i + 1);
                }
            } else {
                // The marker starts with ESC and has no other ESC, so a failed match
                // restarts at 1 on an ESC and at 0 otherwise. The bytes held back were
                // text, since only the ESC is a control character.
                for &held in PASTE_END.get(1..self.matched).unwrap_or_default() {
                    self.take(held);
                }
                self.matched = usize::from(b == ESC);
                if b != ESC {
                    self.take(b);
                }
            }
            if self.seen + i + 1 >= PASTE_LIMIT {
                return Some(i + 1);
            }
        }
        self.seen += bytes.len();
        None
    }

    /// Adds one byte of the paste to `text`: a control character, a byte that is not UTF-8 and
    /// anything past `PASTE_KEEP` characters is left out.
    fn take(&mut self, b: u8) {
        if !self.partial.is_empty() {
            if b & 0xc0 == 0x80 {
                self.partial.push(b);
                if self.partial.first().map(|&lead| utf8_len(lead)) == Some(self.partial.len()) {
                    let ch = std::str::from_utf8(&self.partial)
                        .ok()
                        .and_then(|s| s.chars().next());
                    self.partial.clear();
                    self.keep(ch);
                }
                return;
            }
            // The character was cut short; this byte starts the next.
            self.partial.clear();
        }
        match b {
            0x00..=0x7f => self.keep(Some(char::from(b))),
            lead if utf8_len(lead) > 1 => self.partial.push(lead),
            _ => {}
        }
    }

    /// Appends `ch` unless it is a control character or the text is full.
    fn keep(&mut self, ch: Option<char>) {
        let line = |c: &char| self.whole && matches!(c, '\n' | '\r' | '\t');
        let Some(c) = ch.filter(|c| !c.is_control() || line(c)) else {
            return;
        };
        if self.whole {
            self.over |= self.text.len() + c.len_utf8() > MAX_PASTE;
            if !self.over {
                self.text.push(c);
            }
        } else if self.kept < PASTE_KEEP {
            self.text.push(c);
            self.kept += 1;
        }
    }

    /// What the paste gives once `advance` has consumed it: its text if the end marker came
    /// and any of it was kept.
    pub(super) fn finish(self) -> Option<Input> {
        if self.whole {
            // A paste that cannot be sent in full is said to be, and none of it is given.
            let text = (self.ended && !self.over).then_some(Typed::Paste(self.text));
            return (text.as_ref() != Some(&Typed::Paste(String::new())))
                .then_some(Input::WholePaste(text));
        }
        (self.ended && !self.text.is_empty()).then_some(Input::Paste(self.text))
    }
}
