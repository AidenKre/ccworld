//! Bytes to `Input`: keys, mode-2048 resizes, focus, OSC 99 clicks and cursor position reports.
//! The window's size in pixels and the answer to the graphics query are kept, not given out.
//!
//! Must not know: what keys mean.

use crate::{Base, Input, Key, Mods};
use std::time::Duration;

mod extended;
mod paste;

pub use paste::PASTE_KEEP;
#[cfg(test)]
use paste::PASTE_LIMIT;
use paste::Paste;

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
    /// Keys are being typed into another window: see [`Decoder::set_every_key`].
    every_key: bool,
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
            let control = rest.first().and_then(|&b| control_key(b));
            let next = match control.filter(|_| self.every_key) {
                Some(k) => key(k),
                None => step(rest, self.every_key),
            };
            match next {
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
                    let mut paste = Paste::new(self.every_key);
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

    /// With `every_key`, for keys that are to reach another program: a control byte is its
    /// own [`Key::Ctrl`] (a line feed is Ctrl-J, not Enter), and a paste that starts from now
    /// on comes whole, as `Input::WholePaste`. Without it, as the app reads them for itself.
    pub fn set_every_key(&mut self, every_key: bool) {
        self.every_key = every_key;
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

/// The control key a byte stands for where every key is told apart. Tab, Return, Ctrl-C and
/// Escape keep their own names; kitty sends the byte of Ctrl-H for Ctrl-Backspace, and that
/// of Ctrl-] for Ctrl-5 too.
fn control_key(byte: u8) -> Option<Key> {
    match byte {
        0x03 | 0x09 | 0x0d => None,
        0x01..=0x1a => Some(Key::Ctrl(char::from(byte - 1 + b'a'))),
        0x1d => Some(Key::Ctrl(']')),
        _ => None,
    }
}

fn step(buf: &[u8], typing: bool) -> Step {
    match buf.first() {
        None => Step::Wait,
        Some(&ESC) => escape(buf, typing),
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

fn escape(buf: &[u8], typing: bool) -> Step {
    match buf.get(1) {
        None => Step::Wait,
        Some(b'[') => csi(buf, typing),
        Some(b']' | b'P' | b'_' | b'^' | b'X') => string(buf),
        Some(b'O') => match buf.get(2) {
            None => Step::Wait,
            Some(&b) if (0x40..=0x7e).contains(&b) => {
                let key = match b {
                    b'F' => Some(Key::End),
                    b'H' if typing => Some(Key::of(Mods::NONE, Base::Home)),
                    _ => arrow(b),
                };
                Step::Took(3, key.map(Input::Key))
            }
            Some(_) => key(Key::Esc),
        },
        Some(&b) if typing => extended::alt(b).unwrap_or_else(|| key(Key::Esc)),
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

fn csi(buf: &[u8], typing: bool) -> Step {
    for (i, &b) in buf.iter().enumerate().skip(2) {
        match b {
            0x20..=0x3f => {}
            0x40..=0x7e => {
                let params = buf.get(2..i).unwrap_or_default();
                if params == b"200" && b == b'~' {
                    return Step::Paste(i + 1);
                }
                let input = if extended::takes(params, b, typing) {
                    extended::read(params, b, typing)
                } else {
                    csi_input(params, b)
                };
                return match input {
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
        b'F' if params.is_empty() => Some(Input::Key(Key::End)),
        b'~' => match params {
            b"4" => Some(Input::Key(Key::End)),
            b"5" => Some(Input::Key(Key::PageUp)),
            b"6" => Some(Input::Key(Key::PageDown)),
            _ => None,
        },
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
mod every_key_tests;
#[cfg(test)]
mod extended_tests;
#[cfg(test)]
mod paste_tests;
#[cfg(test)]
mod tests;
