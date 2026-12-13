//! Parses JSON text into a `Value`, whole or an object's members one at a time. Depth is at
//! most 128, checked before recursing.
//!
//! Must not know: what any file means.

use std::fmt;

use crate::Value;

/// The deepest nesting of arrays and objects `parse` accepts.
pub const MAX_DEPTH: usize = 128;

/// Why `parse` refused its input, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// Byte offset in the input at which the problem was found.
    pub offset: usize,
    /// A short fixed description of the problem.
    pub reason: &'static str,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.reason, self.offset)
    }
}

/// Parses the whole of `text` as one JSON value, allowing surrounding whitespace.
///
/// Nesting deeper than `MAX_DEPTH` is an error, so the result is always safe to walk and drop
/// recursively. A lone surrogate escape becomes U+FFFD instead of failing the input.
pub fn parse(text: &str) -> Result<Value, ParseError> {
    parse_with(text, whole)
}

// A closure or `Next::value` would fix the lifetimes of the one `Next` it takes.
fn whole(top: Next<'_, '_>) -> Result<Value, ParseError> {
    top.value()
}

/// Parses as `parse` does, accepting and refusing the same texts, but gives the top value to
/// `read` unread, so that a large object need never be held as one `Value`. What `read` leaves
/// unread is checked all the same.
///
/// `read`, and any closure it gives to [`Next::members`], must return every error it is
/// given: only then is what is refused here refused.
pub fn parse_with<T>(
    text: &str,
    read: impl FnOnce(Next<'_, '_>) -> Result<T, ParseError>,
) -> Result<T, ParseError> {
    let mut p = Parser {
        text,
        b: text.as_bytes(),
        i: 0,
    };
    if p.b.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return p.fail("byte order mark before JSON");
    }
    p.skip_ws();
    let at = p.i;
    let taken = read(Next {
        parser: &mut p,
        depth: 0,
    })?;
    if p.i == at {
        p.value(0)?;
    }
    p.skip_ws();
    if p.i < p.b.len() {
        return p.fail("trailing characters");
    }
    Ok(taken)
}

/// A value the parser has reached and not yet read.
pub struct Next<'p, 'a> {
    parser: &'p mut Parser<'a>,
    depth: usize,
}

impl Next<'_, '_> {
    /// Reads the value whole.
    pub fn value(self) -> Result<Value, ParseError> {
        self.parser.value(self.depth)
    }

    /// Reads an object a member at a time, in source order, duplicate keys and all: `each`
    /// gets the key and the value, unread, and the answer is `None`. A value that is not an
    /// object is read whole and handed back.
    pub fn members(
        self,
        each: impl FnMut(String, Next<'_, '_>) -> Result<(), ParseError>,
    ) -> Result<Option<Value>, ParseError> {
        if self.parser.peek() == Some(b'{') {
            self.parser.members(self.depth, each)?;
            Ok(None)
        } else {
            self.value().map(Some)
        }
    }
}

/// A cursor over the input; `b` is `text` as bytes.
struct Parser<'a> {
    text: &'a str,
    b: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn fail<T>(&self, reason: &'static str) -> Result<T, ParseError> {
        Err(ParseError {
            offset: self.i,
            reason,
        })
    }

    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.i += 1;
        }
    }

    fn expect(&mut self, c: u8, reason: &'static str) -> Result<(), ParseError> {
        if self.peek() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            self.fail(reason)
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value, ParseError> {
        match self.peek() {
            None => self.fail("unexpected end of input"),
            Some(b'{') => self.object(depth),
            Some(b'[') => self.array(depth),
            Some(b'"') => Ok(Value::String(self.string()?)),
            Some(b't') => self.literal(b"true", Value::Bool(true)),
            Some(b'f') => self.literal(b"false", Value::Bool(false)),
            Some(b'n') => self.literal(b"null", Value::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(_) => self.fail("unexpected character"),
        }
    }

    fn literal(&mut self, word: &[u8], value: Value) -> Result<Value, ParseError> {
        if self.b.get(self.i..).is_some_and(|r| r.starts_with(word)) {
            self.i += word.len();
            Ok(value)
        } else {
            self.fail("invalid literal")
        }
    }

    // The depth test comes before any recursive call so hostile input cannot grow the stack.
    fn enter(&self, depth: usize) -> Result<usize, ParseError> {
        if depth >= MAX_DEPTH {
            self.fail("nesting too deep")
        } else {
            Ok(depth + 1)
        }
    }

    fn array(&mut self, depth: usize) -> Result<Value, ParseError> {
        let inner = self.enter(depth)?;
        self.i += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.i += 1;
            return Ok(Value::Array(items));
        }
        loop {
            self.skip_ws();
            items.push(self.value(inner)?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b']') => {
                    self.i += 1;
                    return Ok(Value::Array(items));
                }
                _ => return self.fail("expected ',' or ']'"),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Value, ParseError> {
        let mut members = Vec::new();
        self.members(depth, |key, next| {
            members.push((key, next.value()?));
            Ok(())
        })?;
        Ok(Value::Object(members))
    }

    fn members(
        &mut self,
        depth: usize,
        mut each: impl FnMut(String, Next<'_, '_>) -> Result<(), ParseError>,
    ) -> Result<(), ParseError> {
        let inner = self.enter(depth)?;
        self.i += 1;
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.i += 1;
            return Ok(());
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return self.fail("expected a string key");
            }
            let key = self.string()?;
            self.skip_ws();
            self.expect(b':', "expected ':'")?;
            self.skip_ws();
            let at = self.i;
            each(
                key,
                Next {
                    parser: self,
                    depth: inner,
                },
            )?;
            if self.i == at {
                self.value(inner)?;
            }
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b'}') => {
                    self.i += 1;
                    return Ok(());
                }
                _ => return self.fail("expected ',' or '}'"),
            }
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.i;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.i += 1;
        }
        self.i - start
    }

    fn number(&mut self) -> Result<Value, ParseError> {
        let start = self.i;
        if self.peek() == Some(b'-') {
            self.i += 1;
        }
        match self.peek() {
            Some(b'0') => self.i += 1,
            Some(b'1'..=b'9') => {
                self.digits();
            }
            _ => return self.fail("invalid number"),
        }
        if self.peek() == Some(b'.') {
            self.i += 1;
            if self.digits() == 0 {
                return self.fail("digits expected after '.'");
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.i += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.i += 1;
            }
            if self.digits() == 0 {
                return self.fail("digits expected in exponent");
            }
        }
        match self.text.get(start..self.i) {
            Some(s) => Ok(Value::Number(s.to_string())),
            None => self.fail("invalid number"),
        }
    }

    fn hex4(&self, at: usize) -> Option<u32> {
        let digits = self.b.get(at..at.checked_add(4)?)?;
        let mut v = 0;
        for &d in digits {
            v = v * 16 + char::from(d).to_digit(16)?;
        }
        Some(v)
    }

    // Claude Code is JavaScript and can cut a surrogate pair in half; rejecting that would drop
    // the whole line, so a lone half becomes U+FFFD.
    fn unicode_escape(&mut self, out: &mut String) -> Result<(), ParseError> {
        let Some(first) = self.hex4(self.i) else {
            return self.fail("invalid \\u escape");
        };
        self.i += 4;
        let ch = match first {
            0xD800..=0xDBFF => {
                let escaped = self.b.get(self.i..self.i + 2) == Some(b"\\u");
                let low = self
                    .hex4(self.i + 2)
                    .filter(|l| escaped && (0xDC00..=0xDFFF).contains(l));
                low.and_then(|low| {
                    self.i += 6;
                    char::from_u32(0x1_0000 + ((first - 0xD800) << 10) + (low - 0xDC00))
                })
            }
            _ => char::from_u32(first),
        };
        out.push(ch.unwrap_or(char::REPLACEMENT_CHARACTER));
        Ok(())
    }

    fn string(&mut self) -> Result<String, ParseError> {
        self.i += 1;
        let mut out = String::new();
        loop {
            let start = self.i;
            let stop = self
                .b
                .get(start..)
                .and_then(|r| r.iter().position(|&c| c == b'"' || c == b'\\' || c < 0x20));
            let Some(stop) = stop else {
                self.i = self.b.len();
                return self.fail("unterminated string");
            };
            self.i = start + stop;
            match self.text.get(start..self.i) {
                Some(s) => out.push_str(s),
                None => return self.fail("invalid text in string"),
            }
            match self.peek() {
                Some(b'"') => {
                    self.i += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.i += 1;
                    self.escape(&mut out)?;
                }
                _ => return self.fail("control character in string"),
            }
        }
    }

    fn escape(&mut self, out: &mut String) -> Result<(), ParseError> {
        let c = match self.peek() {
            Some(b'"') => '"',
            Some(b'\\') => '\\',
            Some(b'/') => '/',
            Some(b'b') => '\u{8}',
            Some(b'f') => '\u{c}',
            Some(b'n') => '\n',
            Some(b'r') => '\r',
            Some(b't') => '\t',
            Some(b'u') => {
                self.i += 1;
                return self.unicode_escape(out);
            }
            _ => return self.fail("invalid escape"),
        };
        self.i += 1;
        out.push(c);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
