//! Finds the top-level members of a JSON line without parsing it, and only those the caller
//! asks for.
//!
//! Must not know: what a member means, the facts a line carries.

use ccworld_json::{Value, parse};

use super::BIG_USER_LINE;

/// The raw JSON text of the value of `key` in the object `line`, found only among the
/// object's own members: never inside a nested value or a string. Surrounding whitespace is
/// trimmed and nothing is parsed. `None` when `line` is not an object, has no such member,
/// or ends before the value does.
pub fn top_level_raw<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let [raw] = top_level_members(line, [key]);
    raw
}

/// What [`top_level_raw`] gives for each of `keys`, found in one pass over `line` that stops
/// once every key has its value. The first of duplicate members counts.
pub fn top_level_members<'a, const N: usize>(
    line: &'a str,
    keys: [&str; N],
) -> [Option<&'a str>; N] {
    let mut out = [None; N];
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    let mut str_start = 0;
    let mut expect_key = false;
    let mut found = None;
    // A value runs from its `:` to the next member boundary, even past a later key, so values
    // of several keys can be open at once.
    let mut starts = [None; N];
    for (i, c) in line.bytes().enumerate() {
        if in_str {
            if escaped {
                escaped = false;
            } else if c == b'\\' {
                escaped = true;
            } else if c == b'"' {
                in_str = false;
                if expect_key {
                    expect_key = false;
                    let name = line.get(str_start..i);
                    found = keys.iter().position(|k| Some(*k) == name);
                }
            }
            continue;
        }
        match c {
            b' ' | b'\t' | b'\r' | b'\n' => {}
            _ if depth == 0 && c != b'{' => return out,
            b'"' => {
                in_str = true;
                str_start = i + 1;
            }
            b'{' | b'[' => {
                depth += 1;
                expect_key = depth == 1;
            }
            b':' if depth == 1 => {
                if let Some(k) = found.filter(|&k| out[k].is_none()) {
                    starts[k] = Some(i + 1);
                }
            }
            b',' | b'}' | b']' if depth == 1 => {
                for (k, start) in starts.iter_mut().enumerate() {
                    if let Some(start) = start.take() {
                        out[k] = line.get(start..i).map(str::trim);
                    }
                }
                if c != b',' || out.iter().all(Option::is_some) {
                    return out;
                }
                expect_key = true;
            }
            b'}' | b']' => depth -= 1,
            _ => {}
        }
    }
    out
}

/// The line's top-level `type` without quotes; `None` when there is none or it is not a
/// string free of escapes.
pub fn line_type(line: &str) -> Option<&str> {
    plain_string(top_level_raw(line, "type")?)
}

/// What is wrong with `line` as a transcript line, if anything: `not_an_object` for text that
/// is not a JSON object, `no_type` for an object that names no type. Blank lines are fine.
pub fn line_problem(line: &str) -> Option<&'static str> {
    let text = line.trim();
    if text.is_empty() {
        None
    } else if !text.starts_with('{') {
        Some("not_an_object")
    } else if line_type(text).is_none() {
        Some("no_type")
    } else {
        None
    }
}

/// The text of a raw JSON string that holds no escapes.
pub(super) fn plain_string(raw: &str) -> Option<&str> {
    let inner = raw.strip_prefix('"')?.strip_suffix('"')?;
    (!inner.contains(['"', '\\'])).then_some(inner)
}

/// The members `apply_line` and `user_answered` read from a line over `BIG_USER_LINE`.
const BIG_LINE_KEYS: [&str; 10] = [
    "timestamp",
    "type",
    "toolUseResult",
    "message",
    "origin",
    "isSidechain",
    "isCompactSummary",
    "permissionDecision",
    "toolDenialKind",
    "isMeta",
];

/// A line's top-level members: a short line is scanned once per key asked for, a line over
/// `BIG_USER_LINE` once for all of `BIG_LINE_KEYS`, which are then the only keys it has.
pub(super) enum Members<'a> {
    /// Scanned on demand.
    Short(&'a str),
    /// The raw value of each of `BIG_LINE_KEYS`.
    Big([Option<&'a str>; 10]),
}

impl<'a> Members<'a> {
    pub(super) fn of(line: &'a str) -> Members<'a> {
        if line.len() > BIG_USER_LINE {
            Members::Big(top_level_members(line, BIG_LINE_KEYS))
        } else {
            Members::Short(line)
        }
    }

    pub(super) fn raw(&self, key: &str) -> Option<&'a str> {
        match self {
            Members::Short(line) => top_level_raw(line, key),
            Members::Big(found) => {
                let i = BIG_LINE_KEYS.iter().position(|k| *k == key)?;
                found[i]
            }
        }
    }

    pub(super) fn field(&self, key: &str) -> Option<Value> {
        parse(self.raw(key)?).ok()
    }
}
