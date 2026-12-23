//! Writes a `Value` as JSON text, keeping member order and number text as they are.
//!
//! Must not know: what any file means.

use crate::Value;

/// `s` as a JSON string literal: `"`, `\`, newline, tab, CR, backspace and form feed escaped
/// in their short form (as `JSON.stringify` does), other control characters as `\u00XX`,
/// everything else (non-ASCII too) as it is.
#[must_use]
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    quote_into(s, &mut out);
    out
}

/// Appends the literal `quote` would return, for a writer that reuses one buffer.
pub fn quote_into(s: &str, out: &mut String) {
    out.push('"');
    // Text between two escapes is copied whole, not a character at a time, which took about a
    // third of the history save's encoding time (measured on a 20,000-file history). An escaped
    // byte is ASCII, so every cut falls on a character boundary.
    let mut plain = 0;
    for (at, &byte) in s.as_bytes().iter().enumerate() {
        if byte >= 0x20 && byte != b'"' && byte != b'\\' {
            continue;
        }
        out.push_str(s.get(plain..at).unwrap_or_default());
        plain = at + 1;
        match byte {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\t' => out.push_str("\\t"),
            b'\r' => out.push_str("\\r"),
            0x8 => out.push_str("\\b"),
            0xc => out.push_str("\\f"),
            _ => {
                out.push_str("\\u00");
                for shift in [4, 0] {
                    out.push(char::from_digit(u32::from(byte >> shift) & 0xf, 16).unwrap_or('0'));
                }
            }
        }
    }
    out.push_str(s.get(plain..).unwrap_or_default());
    out.push('"');
}

/// Appends `v`; `indent` is `None` for compact output, else the current nesting level.
/// A `Value::Number` whose text is not a JSON number is written as `null`, so raw text can
/// never change the structure of the output.
pub(crate) fn write_value(v: &Value, indent: Option<usize>, out: &mut String) {
    match v {
        Value::Number(n) if is_number(n) => out.push_str(n),
        Value::Null | Value::Number(_) => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::String(s) => quote_into(s, out),
        Value::Array(items) => {
            write_seq(items, indent, ('[', ']'), out, |item, level, out| {
                write_value(item, level, out);
            });
        }
        Value::Object(members) => {
            write_seq(
                members,
                indent,
                ('{', '}'),
                out,
                |(key, value), level, out| {
                    quote_into(key, out);
                    out.push_str(if level.is_some() { ": " } else { ":" });
                    write_value(value, level, out);
                },
            );
        }
    }
}

/// Writes `items` between `brackets`, each by `item(element, inner_level, out)`.
fn write_seq<T>(
    items: &[T],
    indent: Option<usize>,
    brackets: (char, char),
    out: &mut String,
    item: impl Fn(&T, Option<usize>, &mut String),
) {
    out.push(brackets.0);
    let inner = indent.map(|n| n + 1);
    for (i, element) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        newline(inner, out);
        item(element, inner, out);
    }
    if !items.is_empty() {
        newline(indent, out);
    }
    out.push(brackets.1);
}

/// Starts a new line at `level` when pretty-printing.
fn newline(level: Option<usize>, out: &mut String) {
    if let Some(n) = level {
        out.push('\n');
        for _ in 0..n {
            out.push_str("  ");
        }
    }
}

/// True if `text` is exactly one JSON number: `-? (0 | [1-9][0-9]*) (. [0-9]+)? ([eE] [+-]? [0-9]+)?`.
pub(crate) fn is_number(text: &str) -> bool {
    let b = text.as_bytes();
    let digits = |from: usize| {
        b.get(from..).map_or(0, |rest| {
            rest.iter().take_while(|c| c.is_ascii_digit()).count()
        })
    };
    let mut i = usize::from(b.first() == Some(&b'-'));
    match b.get(i) {
        Some(b'0') => i += 1,
        Some(b'1'..=b'9') => i += digits(i),
        _ => return false,
    }
    if b.get(i) == Some(&b'.') {
        let n = digits(i + 1);
        if n == 0 {
            return false;
        }
        i += 1 + n;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(b.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let n = digits(i);
        if n == 0 {
            return false;
        }
        i += n;
    }
    i == b.len()
}

#[cfg(test)]
mod tests;
