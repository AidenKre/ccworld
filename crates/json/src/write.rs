//! Writes a `Value` as JSON text, keeping member order and number text as they are.
//!
//! Must not know: what any file means.

use crate::Value;

/// `s` as a JSON string literal: `"`, `\`, newline and tab escaped, other control characters
/// as `\u00XX`, everything else (non-ASCII too) as it is.
#[must_use]
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    quote_into(s, &mut out);
    out
}

/// Appends the literal `quote` would return.
fn quote_into(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let n = u32::from(c);
                out.push_str("\\u00");
                for shift in [4, 0] {
                    out.push(char::from_digit((n >> shift) & 0xf, 16).unwrap_or('0'));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Appends `v`; `indent` is `None` for compact output, else the current nesting level.
pub(crate) fn write_value(v: &Value, indent: Option<usize>, out: &mut String) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => out.push_str(n),
        Value::String(s) => quote_into(s, out),
        Value::Array(items) => {
            write_seq(items.len(), indent, ('[', ']'), out, |i, level, out| {
                if let Some(v) = items.get(i) {
                    write_value(v, level, out);
                }
            });
        }
        Value::Object(members) => {
            write_seq(members.len(), indent, ('{', '}'), out, |i, level, out| {
                if let Some((key, value)) = members.get(i) {
                    quote_into(key, out);
                    out.push_str(if level.is_some() { ": " } else { ":" });
                    write_value(value, level, out);
                }
            });
        }
    }
}

/// Writes `len` items between `brackets`, each by `item(index, inner_level, out)`.
fn write_seq(
    len: usize,
    indent: Option<usize>,
    brackets: (char, char),
    out: &mut String,
    item: impl Fn(usize, Option<usize>, &mut String),
) {
    out.push(brackets.0);
    let inner = indent.map(|n| n + 1);
    for i in 0..len {
        if i > 0 {
            out.push(',');
        }
        newline(inner, out);
        item(i, inner, out);
    }
    if len > 0 {
        newline(indent, out);
    }
    out.push(brackets.1);
}

/// Starts a new line at `level` when pretty-printing.
fn newline(level: Option<usize>, out: &mut String) {
    if let Some(n) = level {
        out.push('\n');
        out.push_str(&"  ".repeat(n));
    }
}

#[cfg(test)]
mod tests;
