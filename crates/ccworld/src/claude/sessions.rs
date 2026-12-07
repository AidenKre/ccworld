//! Reads Claude Code's session files.
//!
//! Must not know: state rules, pixels.

use crate::{events, sys, text};
use ccworld_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::Metadata;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The most bytes read from one session file.
pub const MAX_FILE: u64 = 64 * 1024;

/// The status Claude Code writes in a session file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionStatus {
    /// Running a turn.
    Busy,
    /// Waiting for input.
    Idle,
    /// Waiting on the person, as Claude Code writes it around an approval.
    Waiting,
    /// Any other value.
    Other,
}

/// One session file, with fields absent from the file as `None`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionFile {
    /// Process id.
    pub pid: u32,
    /// Session id.
    pub session_id: String,
    /// Working directory as written, for building paths; clean it before drawing it.
    pub cwd: PathBuf,
    /// Name given to the session.
    pub name: Option<String>,
    /// Where the name came from.
    pub name_source: Option<String>,
    /// Status as written.
    pub status: Option<SessionStatus>,
    /// Start time in milliseconds since the epoch.
    pub started_at_ms: Option<u64>,
    /// Time of the last status change in milliseconds since the epoch.
    pub status_updated_at_ms: Option<u64>,
}

/// Reads one session file's text; `None` unless it is a JSON object with a positive `pid`, a
/// `sessionId` that may name a file, and a `cwd`.
///
/// Every other field is optional and a wrongly typed one counts as absent.
#[must_use]
pub fn parse_session(text: &str) -> Option<SessionFile> {
    let v = ccworld_json::parse(text).ok()?;
    let pid = u32::try_from(v.get("pid")?.as_u64()?)
        .ok()
        .filter(|&p| p > 0)?;
    let session_id = v.get("sessionId")?.as_str()?;
    // Kept as written: Claude Code derives its project directory and settings paths from the
    // raw cwd, so a cleaned one points elsewhere. The fleet cleans it for display.
    let cwd = v.get("cwd")?.as_str()?;
    if text::clean(cwd).is_empty() || !events::valid_session_id(session_id) {
        return None;
    }
    let text_of = |k: &str| v.get(k).and_then(Value::as_str).map(text::clean);
    let status = v.get("status").and_then(Value::as_str).map(|s| match s {
        "busy" => SessionStatus::Busy,
        "idle" => SessionStatus::Idle,
        "waiting" => SessionStatus::Waiting,
        _ => SessionStatus::Other,
    });
    Some(SessionFile {
        pid,
        session_id: session_id.to_owned(),
        cwd: PathBuf::from(cwd),
        name: text_of("name"),
        name_source: text_of("nameSource"),
        status,
        started_at_ms: v.get("startedAt").and_then(Value::as_u64),
        status_updated_at_ms: v.get("statusUpdatedAt").and_then(Value::as_u64),
    })
}

/// Reads every `<pid>.json` in `dir`, sorted by pid.
///
/// Other names (the `.key` secrets among them) are never opened. A file that is unreadable,
/// too large, not a regular file, damaged, or whose `pid` differs from its name is skipped.
#[must_use]
pub fn read_sessions(dir: &Path) -> Vec<SessionFile> {
    SessionReader::default().read(dir)
}

/// The session ids the `<pid>.json` files in `dir` name, read as [`read_sessions`] reads
/// them (file existence only, no pid check); an error when `dir` cannot be listed, which
/// says nothing about which sessions are live.
pub fn session_ids(dir: &Path) -> io::Result<BTreeSet<String>> {
    std::fs::read_dir(dir)?;
    Ok(read_sessions(dir)
        .into_iter()
        .map(|s| s.session_id)
        .collect())
}

/// How long a file must have sat unchanged before a read of it is trusted again: a rewrite
/// within the clock's granularity of the last one would otherwise go unseen.
const SETTLE: Duration = Duration::from_secs(1);

/// What a file looked like when read: modification time, length and inode.
type Stamp = (Option<SystemTime>, u64, u64);

/// A session file as last read.
#[derive(Debug)]
struct Seen {
    stamp: Stamp,
    read_at: SystemTime,
    file: Option<SessionFile>,
    /// The file was read whole and its text did not parse, as a rewrite caught half way does.
    damaged: bool,
}

impl Seen {
    /// Whether a file that still looks like `stamp` is surely the one read: its stamp is the
    /// same and the read came [`SETTLE`] after its last change.
    fn holds(&self, stamp: Stamp) -> bool {
        self.stamp == stamp
            && stamp
                .0
                .and_then(|m| self.read_at.duration_since(m).ok())
                .is_some_and(|age| age >= SETTLE)
    }
}

/// Reads the session directory as [`read_sessions`] does, but opens only the files that
/// changed since the last read: a poll of a quiet directory is one `stat` per file, where
/// reading is four calls and a parse.
#[derive(Debug, Default)]
pub struct SessionReader {
    seen: BTreeMap<String, Seen>,
}

impl SessionReader {
    /// The sessions in `dir` as [`read_sessions`] gives them, except that a file whose text
    /// fails to parse, or is cut inside a character, shows its last good content once more.
    /// A file over the size cap, or naming another pid, is skipped at once. A file gone from
    /// `dir` is forgotten.
    pub fn read(&mut self, dir: &Path) -> Vec<SessionFile> {
        let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
        let mut next = BTreeMap::new();
        let mut found = Vec::new();
        for entry in entries {
            let name = entry.file_name();
            let Some(stem) = name.to_str().and_then(|n| n.strip_suffix(".json")) else {
                continue;
            };
            // Only digits name a pid file; this keeps the `.key` secrets and strays unopened.
            if !stem.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let path = entry.path();
            let Some(meta) = std::fs::metadata(&path).ok().filter(Metadata::is_file) else {
                continue;
            };
            let stamp = (meta.modified().ok(), meta.len(), meta.ino());
            let before = self.seen.remove(stem);
            let (seen, last) = match before {
                Some(s) if s.holds(stamp) => (s, None),
                other => {
                    // An open or read error says nothing about the file's content: the last good
                    // read keeps standing in for as long as the errors last, under a stamp no
                    // file has, so the next read tries again (R10: a session shows while its
                    // file exists).
                    let Ok(bytes) = sys::read_capped_bytes(&path, MAX_FILE) else {
                        if let Some(mut old) = other {
                            found.extend(old.file.clone());
                            old.stamp = (None, u64::MAX, 0);
                            next.insert(stem.to_owned(), old);
                        }
                        continue;
                    };
                    // Bytes that are not UTF-8 are a rewrite cut inside a character: as damaged
                    // as text that fails to parse.
                    let parsed = bytes
                        .as_deref()
                        .map(|b| std::str::from_utf8(b).ok().and_then(parse_session));
                    let damaged = parsed.as_ref().is_some_and(Option::is_none);
                    let file = parsed.flatten().filter(|s| s.pid.to_string() == stem);
                    let last = other.and_then(|s| s.file);
                    (
                        Seen {
                            stamp,
                            read_at: SystemTime::now(),
                            file,
                            damaged,
                        },
                        last,
                    )
                }
            };
            // A file caught mid-rewrite fails to parse; its last good content stands in for
            // this one read so the session's trackers are not dropped. The failed read is what
            // is remembered, so a file that stays damaged is dropped at the next read. Only a
            // parse failure earns this: a file past the size cap or naming another pid is
            // skipped at once, as R10 says (docs/decisions/0021).
            let stand_in = if seen.damaged { last } else { None };
            found.extend(seen.file.clone().or(stand_in));
            next.insert(stem.to_owned(), seen);
        }
        self.seen = next;
        found.sort_by_key(|s| s.pid);
        found
    }
}

/// The two places Claude Code may keep a session's transcript under `projects_dir`.
///
/// The first turns `/` and `.` of `cwd` into `-`; the second turns every character outside
/// `[A-Za-z0-9-]` into `-`. Which one Claude Code uses for other characters is not verified,
/// so the caller tries both. `session_id` must already have passed
/// [`events::valid_session_id`].
#[must_use]
pub fn transcript_candidates(projects_dir: &Path, cwd: &Path, session_id: &str) -> [PathBuf; 2] {
    let cwd = cwd.to_string_lossy();
    let file = format!("{session_id}.jsonl");
    let make = |keep: fn(char) -> bool| {
        let dir: String = cwd.chars().map(|c| if keep(c) { c } else { '-' }).collect();
        projects_dir.join(dir).join(&file)
    };
    [
        make(|c| c != '/' && c != '.'),
        make(|c| c.is_ascii_alphanumeric() || c == '-'),
    ]
}

#[cfg(test)]
mod tests;
