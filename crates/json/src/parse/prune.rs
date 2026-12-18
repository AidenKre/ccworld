//! Parsing that keeps only the object members a reader will look at.
//!
//! Must not know: what any member means, or who is reading.

use std::borrow::Cow;

use super::{ParseError, Parser};
use crate::Value;

/// Parses `text` as `parse` does, accepting and refusing exactly the same text, but drops every
/// object member for which `keep(depth, key)` is false before it is built. `depth` is how many
/// arrays and objects enclose the object holding the member (0 for the top value), and `key` is
/// the member's name unescaped. A dropped member's value is still checked, so the answer is
/// `Ok` for the same texts as `parse`; what is left is `parse`'s result with those members cut
/// out, order and duplicates of the others kept.
pub fn parse_pruned(text: &str, keep: &dyn Fn(usize, &str) -> bool) -> Result<Value, ParseError> {
    let mut p = Parser {
        text,
        b: text.as_bytes(),
        i: 0,
    };
    p.start()?;
    let value = p.value_pruned(0, keep)?;
    p.end()?;
    Ok(value)
}

impl<'a> Parser<'a> {
    fn value_pruned(
        &mut self,
        depth: usize,
        keep: &dyn Fn(usize, &str) -> bool,
    ) -> Result<Value, ParseError> {
        match self.peek() {
            Some(b'{') => self.object_pruned(depth, keep),
            Some(b'[') => self.array_pruned(depth, keep),
            _ => self.value(depth),
        }
    }

    fn array_pruned(
        &mut self,
        depth: usize,
        keep: &dyn Fn(usize, &str) -> bool,
    ) -> Result<Value, ParseError> {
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
            items.push(self.value_pruned(inner, keep)?);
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

    fn object_pruned(
        &mut self,
        depth: usize,
        keep: &dyn Fn(usize, &str) -> bool,
    ) -> Result<Value, ParseError> {
        let (inner, empty) = self.open_object(depth)?;
        let mut members = Vec::new();
        if !empty {
            loop {
                let key = self.key_text()?;
                if keep(depth, &key) {
                    members.push((key.into_owned(), self.value_pruned(inner, keep)?));
                } else {
                    self.skip_value(inner)?;
                }
                if !self.more()? {
                    break;
                }
            }
        }
        Ok(Value::Object(members))
    }

    // A key without escapes is borrowed from the text, since most keys that are dropped are
    // never needed as a `String`.
    fn key_text(&mut self) -> Result<Cow<'a, str>, ParseError> {
        self.skip_ws();
        if self.peek() != Some(b'"') {
            return self.fail("expected a string key");
        }
        let start = self.i + 1;
        let plain = string_stop(self.b, start)
            .filter(|&n| self.b.get(n) == Some(&b'"'))
            .and_then(|n| self.text.get(start..n));
        let key = match plain {
            Some(s) => {
                self.i = start + s.len() + 1;
                Cow::Borrowed(s)
            }
            None => Cow::Owned(self.string()?),
        };
        self.skip_ws();
        self.expect(b':', "expected ':'")?;
        self.skip_ws();
        Ok(key)
    }

    // Checks one value against the same grammar and depth limit as `value`, building nothing.
    fn skip_value(&mut self, depth: usize) -> Result<(), ParseError> {
        match self.peek() {
            Some(b'{') => self.skip_object(depth),
            Some(b'[') => self.skip_array(depth),
            Some(b'"') => self.skip_string(),
            Some(b'-' | b'0'..=b'9') => self.scan_number(),
            _ => self.value(depth).map(drop),
        }
    }

    fn skip_array(&mut self, depth: usize) -> Result<(), ParseError> {
        let inner = self.enter(depth)?;
        self.i += 1;
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.i += 1;
            return Ok(());
        }
        loop {
            self.skip_ws();
            self.skip_value(inner)?;
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b']') => {
                    self.i += 1;
                    return Ok(());
                }
                _ => return self.fail("expected ',' or ']'"),
            }
        }
    }

    fn skip_object(&mut self, depth: usize) -> Result<(), ParseError> {
        let (inner, empty) = self.open_object(depth)?;
        if !empty {
            loop {
                self.key_text()?;
                self.skip_value(inner)?;
                if !self.more()? {
                    break;
                }
            }
        }
        Ok(())
    }

    // Walks a string as `string` does, so a bad escape fails at the same byte, but the text
    // is not copied: only an escape lands in `scratch`, and it is emptied before the next.
    fn skip_string(&mut self) -> Result<(), ParseError> {
        self.i += 1;
        let mut scratch = String::new();
        loop {
            let Some(stop) = string_stop(self.b, self.i) else {
                self.i = self.b.len();
                return self.fail("unterminated string");
            };
            self.i = stop;
            match self.peek() {
                Some(b'"') => {
                    self.i += 1;
                    return Ok(());
                }
                Some(b'\\') => {
                    self.i += 1;
                    self.escape(&mut scratch)?;
                    scratch.clear();
                }
                _ => return self.fail("control character in string"),
            }
        }
    }
}

/// The index in `b`, at or after `from`, of the first quote, backslash or control character.
// A string's text is mostly neither, so eight bytes are tested at once. In each test the lowest
// flagged byte is exact (a borrow only spoils the bytes above it), so the first hit of the three
// is found without walking the chunk; the last bytes, fewer than eight, are walked.
fn string_stop(b: &[u8], from: usize) -> Option<usize> {
    const ONES: u64 = u64::from_le_bytes([1; 8]);
    const HIGH: u64 = ONES << 7;
    let rest = b.get(from..)?;
    let mut at = 0;
    while let Some(chunk) = rest.get(at..at + 8) {
        let Ok(bytes) = <[u8; 8]>::try_from(chunk) else {
            break;
        };
        let w = u64::from_le_bytes(bytes);
        let zero = |x: u64| x.wrapping_sub(ONES) & !x & HIGH;
        let hit = zero(w ^ (ONES * u64::from(b'"')))
            | zero(w ^ (ONES * u64::from(b'\\')))
            | (w.wrapping_sub(ONES * 0x20) & !w & HIGH);
        if hit != 0 {
            let byte = usize::try_from(hit.trailing_zeros() / 8).ok()?;
            return Some(from + at + byte);
        }
        at += 8;
    }
    let walked = rest.get(at..)?;
    let hit = walked
        .iter()
        .position(|&c| c == b'"' || c == b'\\' || c < 0x20)?;
    Some(from + at + hit)
}

#[cfg(test)]
mod tests;
