//! Bytes to `Input`: keys, mode-2048 resizes, focus, OSC 99 clicks and cursor position reports.
//! The window's size in pixels and the answer to the graphics query are kept, not given out.
//!
//! Must not know: what keys mean.

use crate::{Input, Key};
use std::time::Duration;

/// The most bytes of an unfinished sequence kept; more than this is treated as garbage and
/// discarded.
pub const MAX_PENDING: usize = 4096;

const ESC: u8 = 0x1b;
const BEL: u8 = 0x07;

/// Turns the bytes read from standard input into `Input`s, holding back any sequence that has
/// not fully arrived.
#[derive(Debug, Default)]
pub struct Decoder {
    pending: Vec<u8>,
    skip: Option<Skip>,
    paste: Option<Paste>,
    /// The window in pixels, as the last resize report said.
    pixels: Option<(u16, u16)>,
    /// The graphics query was answered with `OK`.
    images: bool,
}

/// The sequence that ends a bracketed paste.
const PASTE_END: &[u8] = b"\x1b[201~";

/// The most bytes of one bracketed paste read while waiting for its end marker. This is only the
/// way out when the end marker never arrives (a terminal that died mid-paste, a lost byte): past
/// it decoding resumes, nothing of that paste is given, and its tail would otherwise arrive as
/// keys. A megabyte is far more than anyone pastes into a TUI by hand.
const PASTE_LIMIT: usize = 1 << 20;

/// The most characters of one paste that `Input::Paste` carries. The longest text field of the
/// app holds 24 cells; the rest of a longer paste is read to its end marker and dropped, so
/// a paste of any size never holds more than a few hundred bytes.
pub const PASTE_KEEP: usize = 256;

/// A bracketed paste being read up to its end marker.
#[derive(Debug, Default)]
struct Paste {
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
}

impl Paste {
    /// How many of `bytes` belong to the paste (its end marker included), or `None` if all of
    /// them do and the end has not come.
    fn advance(&mut self, bytes: &[u8]) -> Option<usize> {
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
        if let Some(c) = ch.filter(|c| !c.is_control())
            && self.kept < PASTE_KEEP
        {
            self.text.push(c);
            self.kept += 1;
        }
    }

    /// What the paste gives once `advance` has consumed it: its text if the end marker came
    /// and any of it was kept.
    fn finish(self) -> Option<Input> {
        (self.ended && !self.text.is_empty()).then_some(Input::Paste(self.text))
    }
}

/// The most bytes dropped while looking for the end of an oversized sequence, so that a
/// stream that never ends it cannot hold the decoder forever.
const SKIP_LIMIT: usize = 16 * MAX_PENDING;

/// An oversized sequence being dropped up to its end.
#[derive(Debug)]
struct Skip {
    /// A string ends at BEL or ESC and a backslash; a CSI ends at a final byte.
    string: bool,
    /// The last byte dropped was ESC.
    esc: bool,
    /// Bytes dropped so far.
    seen: usize,
}

impl Skip {
    /// How many of `bytes` belong to the dropped sequence, or `None` if all of them do and
    /// the end has not come.
    fn advance(&mut self, bytes: &[u8]) -> Option<usize> {
        for (i, &b) in bytes.iter().enumerate() {
            let ended = if self.string {
                b == BEL || (self.esc && b == b'\\')
            } else {
                (0x40..=0x7e).contains(&b)
            };
            self.esc = b == ESC;
            if ended || self.seen + i + 1 >= SKIP_LIMIT {
                return Some(i + 1);
            }
        }
        self.seen += bytes.len();
        None
    }
}

/// What reading the front of the pending bytes gave.
enum Step {
    /// The sequence is not complete yet.
    Wait,
    /// This many bytes were used, giving this input if any.
    Took(usize, Option<Input>),
    /// A bracketed paste starts after these bytes.
    Paste(usize),
    /// A resize report of this many bytes, with the window's (width, height) in pixels if it
    /// says them.
    Resize(usize, Input, Option<(u16, u16)>),
    /// The answer of this many bytes that the terminal shows images.
    Images(usize),
}

impl Decoder {
    /// A decoder with nothing pending.
    #[must_use]
    pub fn new() -> Decoder {
        Decoder::default()
    }

    /// Adds `bytes` and returns every input now complete, oldest first. An incomplete
    /// sequence waits for the next call; more than `MAX_PENDING` waiting bytes are discarded.
    /// Everything between a bracketed paste's start and end markers becomes one
    /// `Input::Paste` of its printable text, however many calls it spans; a paste whose end
    /// marker does not come within `PASTE_LIMIT` bytes gives nothing. `flush` does not end a
    /// paste, because a paste can pause between reads.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Input> {
        let mut bytes = bytes;
        let mut out = Vec::new();
        if let Some(skip) = &mut self.skip {
            let Some(n) = skip.advance(bytes) else {
                return Vec::new();
            };
            bytes = bytes.get(n..).unwrap_or_default();
            self.skip = None;
        }
        if let Some(paste) = &mut self.paste {
            let Some(n) = paste.advance(bytes) else {
                return Vec::new();
            };
            bytes = bytes.get(n..).unwrap_or_default();
            out.extend(self.paste.take().and_then(Paste::finish));
        }
        self.pending.extend_from_slice(bytes);
        let mut at = 0;
        while let Some(rest) = self.pending.get(at..).filter(|r| !r.is_empty()) {
            match step(rest) {
                Step::Wait => break,
                Step::Took(n, input) => {
                    at += n;
                    out.extend(input);
                }
                Step::Resize(n, input, pixels) => {
                    at += n;
                    self.pixels = pixels;
                    out.push(input);
                }
                Step::Images(n) => {
                    at += n;
                    self.images = true;
                }
                Step::Paste(n) => {
                    at += n;
                    let mut paste = Paste::default();
                    let rest = self.pending.get(at..).unwrap_or_default();
                    if let Some(used) = paste.advance(rest) {
                        at += used;
                        out.extend(paste.finish());
                    } else {
                        at = self.pending.len();
                        self.paste = Some(paste);
                    }
                }
            }
        }
        self.pending.drain(..at);
        if self.pending.len() > MAX_PENDING {
            // What is left is the start of one sequence; its tail must not arrive as keys.
            let string = self.pending.get(1) != Some(&b'[');
            let esc = self.pending.last() == Some(&ESC);
            self.skip = Some(Skip {
                string,
                esc,
                seen: 0,
            });
            self.pending.clear();
        }
        out
    }

    /// The window as (width, height) in pixels, as the last resize report said; `None` when
    /// no report came or the last said nothing or 0.
    #[must_use]
    pub fn window_pixels(&self) -> Option<(u16, u16)> {
        self.pixels
    }

    /// Whether the terminal has answered that it shows images.
    #[must_use]
    pub fn shows_images(&self) -> bool {
        self.images
    }

    /// Gives up on what is pending: a lone Escape becomes `Key::Esc`, any other partial
    /// sequence is dropped.
    pub fn flush(&mut self) -> Vec<Input> {
        let lone_esc = self.pending == [ESC];
        self.pending.clear();
        self.skip = None;
        if lone_esc {
            vec![Input::Key(Key::Esc)]
        } else {
            Vec::new()
        }
    }

    /// How long to wait for more bytes when `left` remains: at most `idle` while `flush` has
    /// something to give up on, else all of `left`, so a quiet terminal wakes nobody early.
    #[must_use]
    pub fn wait(&self, left: Duration, idle: Duration) -> Duration {
        // Exactly the state `flush` clears; a paste is left out because `flush` leaves it.
        if self.pending.is_empty() && self.skip.is_none() {
            left
        } else {
            left.min(idle)
        }
    }
}

fn key(k: Key) -> Step {
    Step::Took(1, Some(Input::Key(k)))
}

fn step(buf: &[u8]) -> Step {
    match buf.first() {
        None => Step::Wait,
        Some(&ESC) => escape(buf),
        Some(0x0d | 0x0a) => key(Key::Enter),
        Some(0x09) => key(Key::Tab),
        Some(0x7f | 0x08) => key(Key::Backspace),
        Some(0x03) => key(Key::CtrlC),
        Some(0x00..=0x1f) => Step::Took(1, None),
        Some(&lead) => text(buf, utf8_len(lead)),
    }
}

/// The length of the UTF-8 character starting with `lead`, or 1 for a byte that starts none.
fn utf8_len(lead: u8) -> usize {
    match lead {
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => 1,
    }
}

fn text(buf: &[u8], len: usize) -> Step {
    let Some(bytes) = buf.get(..len) else {
        // A prefix that is already invalid is dropped now, not held until the rest arrives.
        let valid_so_far = buf.iter().skip(1).all(|b| b & 0xc0 == 0x80);
        return if valid_so_far {
            Step::Wait
        } else {
            Step::Took(1, None)
        };
    };
    match std::str::from_utf8(bytes) {
        Ok(s) => {
            let ch = s.chars().next().filter(|c| !c.is_control());
            Step::Took(len, ch.map(|c| Input::Key(Key::Char(c))))
        }
        Err(_) => Step::Took(1, None),
    }
}

fn escape(buf: &[u8]) -> Step {
    match buf.get(1) {
        None => Step::Wait,
        Some(b'[') => csi(buf),
        Some(b']' | b'P' | b'_' | b'^' | b'X') => string(buf),
        Some(b'O') => match buf.get(2) {
            None => Step::Wait,
            Some(&b) if (0x40..=0x7e).contains(&b) => Step::Took(3, arrow(b).map(Input::Key)),
            Some(_) => key(Key::Esc),
        },
        // ESC and a printable byte both pending before the idle flush is Alt+key, which is
        // neither Esc nor that key; the decoder cannot tell it from an Esc typed just before
        // the key. A control byte (Ctrl-C, Enter) is not Alt+key and stays its own key. A real
        // Esc reaches here alone and is flushed after a pause.
        Some(0x20..=0x7e) => Step::Took(2, None),
        Some(_) => key(Key::Esc),
    }
}

fn arrow(final_byte: u8) -> Option<Key> {
    match final_byte {
        b'A' => Some(Key::Up),
        b'B' => Some(Key::Down),
        b'C' => Some(Key::Right),
        b'D' => Some(Key::Left),
        _ => None,
    }
}

fn csi(buf: &[u8]) -> Step {
    for (i, &b) in buf.iter().enumerate().skip(2) {
        match b {
            0x20..=0x3f => {}
            0x40..=0x7e => {
                let params = buf.get(2..i).unwrap_or_default();
                if params == b"200" && b == b'~' {
                    return Step::Paste(i + 1);
                }
                return match csi_input(params, b) {
                    Some(input @ Input::Resize { .. }) => {
                        Step::Resize(i + 1, input, pixels(params))
                    }
                    input => Step::Took(i + 1, input),
                };
            }
            // A byte that cannot be in a sequence ends it; it is decoded on its own.
            _ => return Step::Took(i, None),
        }
    }
    Step::Wait
}

fn csi_input(params: &[u8], final_byte: u8) -> Option<Input> {
    match final_byte {
        b'Z' if params.is_empty() => Some(Input::Key(Key::BackTab)),
        b'I' if params.is_empty() => Some(Input::FocusGained),
        b'O' if params.is_empty() => Some(Input::FocusLost),
        b'A'..=b'D' => arrow(final_byte).map(Input::Key),
        b'R' => match numbers(params)?.as_slice() {
            &[row, col] => Some(Input::CursorReport { row, col }),
            _ => None,
        },
        b't' => match numbers(params)?.as_slice() {
            &[48, rows, cols, ..] => Some(Input::Resize { cols, rows }),
            _ => None,
        },
        _ => None,
    }
}

/// The (width, height) of a resize report's last two numbers, both more than 0.
fn pixels(params: &[u8]) -> Option<(u16, u16)> {
    match numbers(params)?.as_slice() {
        &[_, _, _, height, width] if height > 0 && width > 0 => Some((width, height)),
        _ => None,
    }
}

/// The `;`-separated numbers in `params`, or `None` if any part is not a plain number.
fn numbers(params: &[u8]) -> Option<Vec<u16>> {
    std::str::from_utf8(params)
        .ok()?
        .split(';')
        .map(|p| p.parse().ok())
        .collect()
}

/// What follows ESC in the answer to `graphics::QUERY` from a terminal that shows images.
const IMAGES_OK: &[u8] = b"_Gi=31;OK";

/// An OSC, DCS, APC, PM or SOS string, ended by BEL or by ESC followed by a backslash.
fn string(buf: &[u8]) -> Step {
    for (i, &b) in buf.iter().enumerate().skip(2) {
        match b {
            BEL => return Step::Took(i + 1, osc_input(buf, i)),
            ESC => match buf.get(i + 1) {
                None => return Step::Wait,
                Some(b'\\') if buf.get(1..i) == Some(IMAGES_OK) => return Step::Images(i + 2),
                Some(b'\\') => return Step::Took(i + 2, osc_input(buf, i)),
                // A new sequence starts here, so this string was cut short.
                Some(_) => return Step::Took(i, None),
            },
            _ => {}
        }
    }
    Step::Wait
}

/// The click report in the string `buf[..end]`, if it is one.
fn osc_input(buf: &[u8], end: usize) -> Option<Input> {
    if buf.get(1) != Some(&b']') {
        return None;
    }
    let body = std::str::from_utf8(buf.get(2..end)?).ok()?;
    let mut parts = body.splitn(3, ';');
    let (code, meta, payload) = (parts.next()?, parts.next()?, parts.next()?);
    if code != "99" || !payload.is_empty() {
        return None;
    }
    // Only an activation is a click; `p=close` and the like are not.
    let mut keys = meta.split(':');
    if keys.any(|kv| kv.starts_with("p=") && kv != "p=report") {
        return None;
    }
    let id = meta.split(':').find_map(|kv| kv.strip_prefix("i="))?;
    let valid = (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    valid.then(|| Input::NotificationClicked { id: id.to_string() })
}

#[cfg(test)]
mod paste_tests;
#[cfg(test)]
mod tests;
