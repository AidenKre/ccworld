//! ccworld's event line format (ADR 0006) and its safe append: the hook writes one small line
//! per Claude Code event to `<dir>/<session>.jsonl`, and the file stays bounded even while
//! ccworld is not running. Tailing and pruning are in `reader`.
//!
//! Must not know: Claude Code's hook JSON, or where the state directory is.

pub mod ledger;
pub mod name;
pub mod reader;

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::iter;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

use ccworld_json::Value;
use ccworld_json::write::quote;

use crate::sys;
use name::HookEvent;

/// One line of ccworld's event files. `seq` is the append order, set by the reader.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct EventLine {
    /// Time in milliseconds since the epoch.
    pub ts_ms: u64,
    /// Append order.
    pub seq: u64,
    /// Which event.
    pub event: HookEvent,
    /// Session id.
    pub session_id: String,
    /// Subagent id, when the event came from a subagent.
    pub agent_id: Option<String>,
    /// Tool name.
    pub tool: Option<String>,
    /// Id of the tool call.
    pub tool_use_id: Option<String>,
    /// Short detail text. For a prompt another session sent, that sender's name.
    pub detail: Option<String>,
    /// For a notification, its kind (Claude Code's `notification_type`, such as
    /// `permission_prompt` or `idle_prompt`), verbatim: the state machine reads it from here.
    /// For a prompt another session sent, that sender's mode.
    pub note: Option<String>,
    /// Error text.
    pub error: Option<String>,
    /// Source of a session start; `peer` for a prompt another session sent.
    pub source: Option<String>,
    /// Background tasks running.
    pub background_tasks: u32,
    /// Of those, the ones that are not agents: shells, monitors, servers.
    pub background_jobs: u32,
    /// Path of the transcript file.
    pub transcript_path: Option<String>,
    /// For an edit, the hash of the whole path of the file (docs/decisions/0184).
    pub file: Option<u64>,
    /// For an edit inside a repository, the hash of the main repository's folder and the path
    /// inside the working copy, so it is the same in every worktree.
    pub place: Option<u64>,
}

/// Every line [`encode`] returns, newline included, is shorter than this many bytes.
pub const MAX_LINE: usize = 4096;

/// A session's file longer than this many bytes is renamed to [`rotated_name`] before the
/// next append.
pub const ROTATE_AT: u64 = 8 * 1024 * 1024;

/// The format version written as `v`; a reader skips any other.
const VERSION: u64 = 1;

/// The longest token [`is_token`] accepts, in bytes.
const MAX_TOKEN: usize = 128;

/// Chars kept of `detail`.
const MAX_DETAIL: usize = 200;

/// The most chars a `transcript` path may have. A longer one is left out whole: a cut path
/// can name another file.
pub const MAX_TRANSCRIPT: usize = 4096;

/// Chars kept of `event`, `note`, `error` and `source`.
const MAX_TEXT: usize = 128;

/// Keys given up, in this order, when a line would reach [`MAX_LINE`]. Without both, the
/// widest line possible is 3792 bytes, so nothing else is ever dropped.
const DROP_ORDER: [&str; 2] = ["detail", "transcript"];

/// True if `s` is 1 to 128 bytes of `A-Z`, `a-z`, `0-9`, `_` and `-`: the shape of session,
/// agent and tool-call ids and tool names, safe as a file name and never needing a cut.
#[must_use]
pub fn is_token(s: &str) -> bool {
    (1..=MAX_TOKEN).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// True if `id` may name a session's file: [`is_token`].
#[must_use]
pub fn valid_session_id(id: &str) -> bool {
    is_token(id)
}

/// The name a session's file is renamed to when it passes [`ROTATE_AT`]: `<id>.jsonl.1`.
#[must_use]
pub fn rotated_name(id: &str) -> String {
    format!("{id}.jsonl.1")
}

/// `e` as one line of format v1: a JSON object and a newline, shorter than [`MAX_LINE`] bytes.
///
/// Keys come in the order `v ts event session agent tool tuid detail note error source bg
/// bgj file place transcript`; a `None` or a zero `bg` or `bgj` is left out and `seq` is never written.
/// `file` and `place` are 16 lower-case hex digits. `agent`,
/// `tool` and `tuid` are written as they are when they pass [`is_token`] and left out when
/// not; a `session` that fails it is written as `""`. The free text is cut to 200 chars
/// (`detail`) or 128 (`event`, `note`, `error`, `source`), ending in `…` when cut. The
/// `transcript` path is never cut: it is written whole, or left out when it has more than
/// [`MAX_TRANSCRIPT`] chars. A line that would still reach [`MAX_LINE`] gives up `detail`,
/// then `transcript`.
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
        ("event", string(e.event.name(), MAX_TEXT)),
        ("session", quote(token(Some(&e.session_id)).unwrap_or(""))),
    ];
    let tokens = [
        ("agent", &e.agent_id),
        ("tool", &e.tool),
        ("tuid", &e.tool_use_id),
    ];
    for (key, value) in tokens {
        if let Some(s) = token(value.as_deref()) {
            out.push((key, quote(s)));
        }
    }
    let texts = [
        ("detail", &e.detail, MAX_DETAIL),
        ("note", &e.note, MAX_TEXT),
        ("error", &e.error, MAX_TEXT),
        ("source", &e.source, MAX_TEXT),
    ];
    for (key, value, max) in texts {
        if let Some(s) = value {
            out.push((key, string(s, max)));
        }
    }
    if e.background_tasks != 0 {
        out.push(("bg", e.background_tasks.to_string()));
    }
    if e.background_jobs != 0 {
        out.push(("bgj", e.background_jobs.to_string()));
    }
    for (key, hash) in [("file", e.file), ("place", e.place)] {
        if let Some(hash) = hash {
            out.push((key, format!("\"{hash:016x}\"")));
        }
    }
    if let Some(s) = e
        .transcript_path
        .as_ref()
        .filter(|s| s.chars().count() <= MAX_TRANSCRIPT)
    {
        out.push(("transcript", quote(s)));
    }
    out
}

/// `s` if it is a token.
fn token(s: Option<&str>) -> Option<&str> {
    s.filter(|s| is_token(s))
}

/// The hash that `s` spells, when it is exactly 16 hex digits.
fn hash(s: &str) -> Option<u64> {
    let digits = s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit());
    digits.then(|| u64::from_str_radix(s, 16).ok()).flatten()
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
/// optional key of the wrong type reads as absent, and a `bg` or `bgj` over `u32::MAX` as 0. `seq` is
/// always 0, for the reader to set.
#[must_use]
pub fn decode(line: &str) -> Option<EventLine> {
    let v = ccworld_json::parse(line).ok()?;
    if v.get("v")?.as_u64()? != VERSION {
        return None;
    }
    let s = |key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
    let n = |key: &str| {
        v.get(key)
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0)
    };
    Some(EventLine {
        ts_ms: v.get("ts")?.as_u64()?,
        seq: 0,
        event: s("event")?.as_str().into(),
        session_id: s("session")?,
        agent_id: s("agent"),
        tool: s("tool"),
        tool_use_id: s("tuid"),
        detail: s("detail"),
        note: s("note"),
        error: s("error"),
        source: s("source"),
        background_tasks: n("bg"),
        background_jobs: n("bgj"),
        transcript_path: s("transcript"),
        file: s("file").as_deref().and_then(hash),
        place: s("place").as_deref().and_then(hash),
    })
}

/// Appends `e` as one line to `<dir>/<session>.jsonl`.
///
/// A session id that [`valid_session_id`] refuses is `InvalidInput`, with nothing created.
/// `dir` must pass [`sys::ensure_private_dir`] for `uid`, or nothing is written. A file
/// The file is opened for appending (created with mode 0600). One longer than [`ROTATE_AT`]
/// is renamed to [`rotated_name`], replacing an older one, under a lock on the file and only
/// while the name still points at it, then a fresh file is opened. The whole line goes out in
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
    let file = open_append(&path)?;
    let mut file = rotate_if_full(file, &path, &dir.join(rotated_name(&e.session_id)))?;
    write_line(&mut file, &encode(e))
}

/// Opens `path` for appending, creating it with mode 0600.
fn open_append(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .open(path)
}

/// Returns `file`, opened at `path`, or if it is longer than [`ROTATE_AT`], renames it to
/// `rotated` and returns a fresh file at `path`.
fn rotate_if_full(file: File, path: &Path, rotated: &Path) -> io::Result<File> {
    let held = file.metadata()?;
    if held.len() <= ROTATE_AT {
        return Ok(file);
    }
    // Hooks of one session run in parallel. Only the first to take the lock renames: a later
    // one finds the name on the fresh file, which may already hold the first one's line, and
    // must not move it over `.1`, where the reader would never look for it.
    file.lock()?;
    if fs::symlink_metadata(path).is_ok_and(|now| now.ino() == held.ino()) {
        fs::rename(path, rotated)?;
    }
    open_append(path)
}

/// Writes `line` with one call; fewer bytes written is a `WriteZero` error.
fn write_line(out: &mut impl Write, line: &str) -> io::Result<()> {
    if out.write(line.as_bytes())? == line.len() {
        Ok(())
    } else {
        // The torn line has no newline, so the next line is glued onto it. The reader skips a
        // line it cannot parse, so both events are lost, but nothing worse; the error tells
        // the hook this one did not land.
        Err(io::Error::new(
            ErrorKind::WriteZero,
            "an event line was only partly written",
        ))
    }
}

#[cfg(test)]
mod tests;
