//! Parses JSON from a reader through a window of its text, so that a large object need never be
//! held, as text or as a `Value`, but a member at a time. It accepts and refuses what `parse`
//! does of the same bytes, and refuses bytes that are not UTF-8.
//!
//! Must not know: what any file means, or where the reader gets its bytes.

use std::fmt;
use std::io::{self, Read};

use super::{ParseError, Parser};
use crate::Value;

/// How much of the window must be left past where a step ended or failed for the step not to
/// have been cut short by its end: a literal is judged by looking at its whole length, and
/// `false` is five bytes. A surrogate pair cut by the end needs no more: the string it is in
/// has no closing quote yet, and fails at the end.
const LOOKAHEAD: usize = 5;

/// Why a stream could not be read as JSON.
#[derive(Debug)]
pub enum StreamError {
    /// The reader failed.
    Io(io::Error),
    /// The bytes are not JSON text of at most the given size, or are not UTF-8.
    Text(ParseError),
}

impl From<ParseError> for StreamError {
    fn from(e: ParseError) -> Self {
        StreamError::Text(e)
    }
}

impl fmt::Display for StreamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StreamError::Io(e) => write!(f, "{e}"),
            StreamError::Text(e) => write!(f, "{e}"),
        }
    }
}

/// Parses all of `reader` as one JSON value as `parse` does, but gives the top value to `read`
/// unread, to be taken a member at a time with [`Next::members`]. Not more than `max` bytes are
/// read and not more than about `window` of them are held, but for the member being read.
///
/// `read`, and any closure it gives to [`Next::members`], must return every error it is given:
/// only then is what is refused here refused. An error of the text is given after the rest of
/// the reader has been read, so that a failing reader is told from a refused text as it is when
/// the reader is read whole first.
pub fn parse_stream<T>(
    reader: &mut dyn Read,
    max: u64,
    window: usize,
    read: impl FnOnce(Next<'_, '_>) -> Result<T, StreamError>,
) -> Result<T, StreamError> {
    let mut stream = Stream {
        reader,
        win: String::new(),
        base: 0,
        i: 0,
        tail: Vec::new(),
        eof: false,
        window: window.max(1),
        max,
        read: 0,
    };
    let result = stream.run(read);
    if let Err(StreamError::Text(_)) = &result
        && stream.read <= max
    {
        let rest = max.saturating_add(1) - stream.read;
        io::copy(&mut (&mut *stream.reader).take(rest), &mut io::sink())
            .map_err(StreamError::Io)?;
    }
    result
}

/// A value the stream has reached and not yet read.
pub struct Next<'s, 'r> {
    stream: &'s mut Stream<'r>,
    depth: usize,
}

impl Next<'_, '_> {
    /// Reads the value whole.
    pub fn value(self) -> Result<Value, StreamError> {
        let depth = self.depth;
        self.stream.step(|p| p.value(depth))
    }

    /// Reads an object a member at a time, in source order, duplicate keys and all: `each`
    /// gets the key and the value, unread, and the answer is `None`. A value that is not an
    /// object is read whole and handed back.
    pub fn members(
        self,
        mut each: impl FnMut(String, Next<'_, '_>) -> Result<(), StreamError>,
    ) -> Result<Option<Value>, StreamError> {
        let (stream, depth) = (self.stream, self.depth);
        if !stream.step(|p| Ok(p.peek() == Some(b'{')))? {
            return Next { stream, depth }.value().map(Some);
        }
        let (inner, empty) = stream.step(|p| p.open_object(depth))?;
        if empty {
            return Ok(None);
        }
        loop {
            let key = stream.step(key)?;
            let at = stream.position();
            each(
                key,
                Next {
                    stream,
                    depth: inner,
                },
            )?;
            if stream.position() == at {
                stream.step(|p| p.value(inner))?;
            }
            if !stream.step(more)? {
                return Ok(None);
            }
        }
    }
}

// Free functions, since the lifetimes of a method of `Parser` are fixed where `step` needs
// them left open.
fn start(p: &mut Parser<'_>) -> Result<(), ParseError> {
    p.start()
}

fn end(p: &mut Parser<'_>) -> Result<(), ParseError> {
    p.end()
}

fn key(p: &mut Parser<'_>) -> Result<String, ParseError> {
    p.key()
}

fn more(p: &mut Parser<'_>) -> Result<bool, ParseError> {
    p.more()
}

/// The window: the text read from `base` on, and where the parser is in it.
struct Stream<'r> {
    reader: &'r mut dyn Read,
    win: String,
    base: usize,
    i: usize,
    // Bytes read and not yet text: the front of a character cut by the end of a read.
    tail: Vec<u8>,
    eof: bool,
    window: usize,
    max: u64,
    read: u64,
}

impl Stream<'_> {
    fn run<T>(
        &mut self,
        read: impl FnOnce(Next<'_, '_>) -> Result<T, StreamError>,
    ) -> Result<T, StreamError> {
        self.step(start)?;
        let at = self.position();
        let taken = read(Next {
            stream: self,
            depth: 0,
        })?;
        if self.position() == at {
            self.step(|p| p.value(0))?;
        }
        self.step(end)?;
        Ok(taken)
    }

    /// Where the parser is in the whole input.
    fn position(&self) -> usize {
        self.base + self.i
    }

    // Runs `f` from the parser's place. If it ended, or failed, near the end of what has been
    // read, it may have been cut short, so it is run again from the same place with more read;
    // only a run that did not touch the end is taken.
    fn step<T>(
        &mut self,
        mut f: impl FnMut(&mut Parser<'_>) -> Result<T, ParseError>,
    ) -> Result<T, StreamError> {
        loop {
            let mut p = Parser {
                text: &self.win,
                b: self.win.as_bytes(),
                i: self.i,
            };
            let result = f(&mut p);
            let reached = match &result {
                Ok(_) => p.i,
                Err(e) => e.offset,
            };
            if self.eof || reached + LOOKAHEAD <= self.win.len() {
                let end = p.i;
                return match result {
                    Ok(taken) => {
                        self.i = end;
                        Ok(taken)
                    }
                    Err(e) => Err(StreamError::Text(ParseError {
                        offset: self.base + e.offset,
                        reason: e.reason,
                    })),
                };
            }
            self.fill()?;
        }
    }

    // Drops what the parser has passed and reads on, as much again as is held, so that a
    // member far larger than the window is not read again for every window of it.
    fn fill(&mut self) -> Result<(), StreamError> {
        self.win.drain(..self.i);
        self.base += self.i;
        self.i = 0;
        let want = self.window.max(self.win.len());
        let room = self.max.saturating_add(1) - self.read;
        let ask = u64::try_from(want).unwrap_or(u64::MAX).min(room);
        self.tail.reserve(usize::try_from(ask).unwrap_or(0));
        let got = (&mut *self.reader)
            .take(ask)
            .read_to_end(&mut self.tail)
            .map_err(StreamError::Io)?;
        self.read += got as u64;
        self.eof = (got as u64) < ask;
        if self.read > self.max {
            return Err(self.refuse(0, "more bytes than allowed"));
        }
        let valid = match std::str::from_utf8(&self.tail) {
            Ok(text) => text.len(),
            Err(e) if e.error_len().is_none() && !self.eof => e.valid_up_to(),
            Err(e) => return Err(self.refuse(e.valid_up_to(), "invalid UTF-8")),
        };
        self.win
            .push_str(&String::from_utf8_lossy(&self.tail[..valid]));
        self.tail.drain(..valid);
        Ok(())
    }

    fn refuse(&self, into_tail: usize, reason: &'static str) -> StreamError {
        StreamError::Text(ParseError {
            offset: self.base + self.win.len() + into_tail,
            reason,
        })
    }
}

#[cfg(test)]
mod tests;
