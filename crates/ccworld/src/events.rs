//! ccworld's event line format (ADR 0006) and its safe append: the hook writes one small line
//! per Claude Code event to `<dir>/<session>.jsonl`, and the file stays bounded even while
//! ccworld is not running. Tailing and pruning are in `reader`.
//!
//! Must not know: Claude Code's hook JSON, or where the state directory is.

pub mod reader;

use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::iter;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use ccworld_json::Value;
use ccworld_json::write::quote;

use crate::sys;

/// One line of ccworld's event files. `seq` is the append order, set by the reader.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct EventLine {
    /// Time in milliseconds since the epoch.
    pub ts_ms: u64,
    /// Append order.
    pub seq: u64,
    /// Event name.
    pub event: String,
    /// Session id.
    pub session_id: String,
    /// Subagent id, when the event came from a subagent.
    pub agent_id: Option<String>,
    /// Tool name.
    pub tool: Option<String>,
    /// Id of the tool call.
    pub tool_use_id: Option<String>,
    /// Short detail text.
    pub detail: Option<String>,
    /// For a notification, its kind (Claude Code's `notification_type`, such as
    /// `permission_prompt` or `idle_prompt`), verbatim: the state machine reads it from here.
    pub note: Option<String>,
    /// Error text.
    pub error: Option<String>,
    /// Source of a session start.
    pub source: Option<String>,
    /// Background tasks running.
    pub background_tasks: u32,
    /// Path of the transcript file.
    pub transcript_path: Option<String>,
}

/// Every line [`encode`] returns, newline included, is shorter than this many bytes.
pub const MAX_LINE: usize = 4096;

/// A session's file longer than this many bytes is renamed to [`rotated_name`] before the
/// next append.
pub const ROTATE_AT: u64 = 8 * 1024 * 1024;

/// The format version written as `v`; a reader skips any other.
const VERSION: u64 = 1;

/// The longest session id [`valid_session_id`] accepts, in bytes.
const MAX_ID: usize = 128;

/// Chars kept of `detail`.
const MAX_DETAIL: usize = 200;

/// Chars kept of `transcript`.
const MAX_TRANSCRIPT: usize = 1024;

/// Chars kept of every other string.
const MAX_OTHER: usize = 128;

/// Optional keys in the order they are given up when a line would reach [`MAX_LINE`]: the
/// least needed first. The ids go last because the state machine matches events by them.
const DROP_ORDER: [&str; 8] = [
    "detail",
    "transcript",
    "note",
    "error",
    "source",
    "agent",
    "tool",
    "tuid",
];

/// True if `id` is 1 to 128 chars of `A-Z`, `a-z`, `0-9`, `_` and `-`, and so is safe as a
/// file name.
#[must_use]
pub fn valid_session_id(id: &str) -> bool {
    (1..=MAX_ID).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The name a session's file is renamed to when it passes [`ROTATE_AT`]: `<id>.jsonl.1`.
#[must_use]
pub fn rotated_name(id: &str) -> String {
    format!("{id}.jsonl.1")
}

/// `e` as one line of format v1: a JSON object and a newline, shorter than [`MAX_LINE`] bytes.
///
/// Keys come in the order `v ts event session agent tool tuid detail note error source bg
/// transcript`; a `None` or a zero `bg` is left out and `seq` is never written. Strings are
/// cut to 200 chars (`detail`), 1024 (`transcript`) or 128 (the rest), ending in `…` when
/// cut. A line that would still reach [`MAX_LINE`] gives up `detail`, then `transcript`,
/// then the other optional strings, until it fits.
#[must_use]
pub fn encode(e: &EventLine) -> String {
    let mut fields = fields(e);
    let mut line = render(&fields);
    for key in DROP_ORDER {
        if line.len() < MAX_LINE {
            break;
        }
        fields.retain(|(k, _)| *k != key);
        line = render(&fields);
    }
    line
}

/// Each key that `e` writes, with its value already as JSON text.
fn fields(e: &EventLine) -> Vec<(&'static str, String)> {
    let mut out = vec![
        ("v", VERSION.to_string()),
        ("ts", e.ts_ms.to_string()),
        ("event", string(&e.event, MAX_OTHER)),
        ("session", string(&e.session_id, MAX_OTHER)),
    ];
    let optional = [
        ("agent", &e.agent_id, MAX_OTHER),
        ("tool", &e.tool, MAX_OTHER),
        ("tuid", &e.tool_use_id, MAX_OTHER),
        ("detail", &e.detail, MAX_DETAIL),
        ("note", &e.note, MAX_OTHER),
        ("error", &e.error, MAX_OTHER),
        ("source", &e.source, MAX_OTHER),
    ];
    for (key, value, max) in optional {
        if let Some(s) = value {
            out.push((key, string(s, max)));
        }
    }
    if e.background_tasks != 0 {
        out.push(("bg", e.background_tasks.to_string()));
    }
    if let Some(s) = &e.transcript_path {
        out.push(("transcript", string(s, MAX_TRANSCRIPT)));
    }
    out
}

/// `s` cut to `max` chars, `…` last when cut, as a JSON string literal.
fn string(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return quote(s);
    }
    let cut: String = s
        .chars()
        .take(max.saturating_sub(1))
        .chain(iter::once('…'))
        .collect();
    quote(&cut)
}

/// The object and its newline.
fn render(fields: &[(&str, String)]) -> String {
    let members: Vec<String> = fields
        .iter()
        .map(|(key, value)| format!("\"{key}\":{value}"))
        .collect();
    format!("{{{}}}\n", members.join(","))
}

/// Reads one line written by [`encode`], or `None` unless it is a JSON object with `v` 1, a
/// whole non-negative `ts` and string `event` and `session`.
///
/// Unknown keys are ignored, so a later writer may add some without a new version; an
/// optional key of the wrong type reads as absent, and a `bg` over `u32::MAX` as 0. `seq` is
/// always 0, for the reader to set.
#[must_use]
pub fn decode(line: &str) -> Option<EventLine> {
    let v = ccworld_json::parse(line).ok()?;
    if v.get("v")?.as_u64()? != VERSION {
        return None;
    }
    let s = |key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
    Some(EventLine {
        ts_ms: v.get("ts")?.as_u64()?,
        seq: 0,
        event: s("event")?,
        session_id: s("session")?,
        agent_id: s("agent"),
        tool: s("tool"),
        tool_use_id: s("tuid"),
        detail: s("detail"),
        note: s("note"),
        error: s("error"),
        source: s("source"),
        background_tasks: v
            .get("bg")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0),
        transcript_path: s("transcript"),
    })
}

/// Appends `e` as one line to `<dir>/<session>.jsonl`.
///
/// A session id that [`valid_session_id`] refuses is `InvalidInput`, with nothing created.
/// `dir` must pass [`sys::ensure_private_dir`] for `uid`, or nothing is written. A file
/// longer than [`ROTATE_AT`] is first renamed to [`rotated_name`], replacing an older one.
/// The file is opened for appending (created with mode 0600) and the whole line goes out in
/// one `write`, so lines from concurrent hooks never interleave; a short write is an error.
pub fn append(dir: &Path, uid: u32, e: &EventLine) -> io::Result<()> {
    if !valid_session_id(&e.session_id) {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "a session id must be 1 to 128 of A-Z a-z 0-9 _ -",
        ));
    }
    sys::ensure_private_dir(dir, uid)?;
    let path = dir.join(format!("{}.jsonl", e.session_id));
    rotate_if_full(&path, &dir.join(rotated_name(&e.session_id)))?;
    let line = encode(e);
    let mut file = OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .open(&path)?;
    if file.write(line.as_bytes())? == line.len() {
        Ok(())
    } else {
        Err(io::Error::new(
            ErrorKind::WriteZero,
            "an event line was only partly written",
        ))
    }
}

/// Renames `path` to `rotated` if it is longer than [`ROTATE_AT`].
fn rotate_if_full(path: &Path, rotated: &Path) -> io::Result<()> {
    let result = match fs::symlink_metadata(path) {
        Ok(meta) if meta.len() > ROTATE_AT => fs::rename(path, rotated),
        Ok(_) => Ok(()),
        Err(e) => Err(e),
    };
    match result {
        // Missing: the first event of a session, or another hook rotated it first.
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

#[cfg(test)]
mod tests;
