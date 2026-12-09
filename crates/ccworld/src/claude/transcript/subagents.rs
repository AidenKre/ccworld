//! Follows the transcripts of one session's subagents for the output they write: the
//! `agent-*.jsonl` files under `<transcript without .jsonl>/subagents/`, a workflow's two
//! folders further down. A session can leave thousands of them behind, so only those written
//! lately are read.
//!
//! Must not know: state rules, pixels, the session's own facts.

use std::collections::BTreeMap;
use std::fs::{self, DirEntry};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use ccworld_json::{Value, parse};

use super::{RATE_SPAN_MS, READ_BUDGET, line_type};
use crate::clock::parse_iso_ms;
use crate::jsonl::Tail;

/// Milliseconds between looks through the folder: each costs a `stat` per file in it.
const SCAN_MS: u64 = 5_000;
/// A file not written for this long is not followed. Longer than the rate's span, so nothing
/// such a file holds could still count.
const FRESH_MS: u64 = 60_000;
/// The most files followed at once; the latest written win.
const MAX_FOLLOWED: usize = 32;
/// Folders looked into below `subagents`: `workflows/<run>/`.
const MAX_DEPTH: u8 = 2;
/// Bytes of each file replayed when it is first followed.
const REPLAY: u64 = 1 << 20;
/// How long a counted reply's id is remembered, so that neither its later lines nor a file
/// followed a second time count it again.
const REMEMBER_MS: u64 = 600_000;

/// The followed subagent transcripts of one session.
pub(super) struct Subagents {
    /// The `subagents` folder, which may not exist.
    dir: PathBuf,
    /// When the folder was last looked through.
    scanned_ms: Option<u64>,
    /// The files followed now.
    files: BTreeMap<PathBuf, Tail>,
    /// Time of each reply counted lately, by `message.id`.
    counted: BTreeMap<String, u64>,
}

impl Subagents {
    /// Those of the session whose own transcript is `transcript`.
    pub(super) fn beside(transcript: &Path) -> Subagents {
        Subagents {
            dir: transcript.with_extension("").join("subagents"),
            scanned_ms: None,
            files: BTreeMap::new(),
            counted: BTreeMap::new(),
        }
    }

    /// Adds to `output` a (`ts_ms`, output tokens) sample for each reply newly seen inside
    /// the rate's span, and drops the samples that have left it; true when one was added.
    /// A file that cannot be read adds nothing.
    pub(super) fn poll(&mut self, now_ms: u64, output: &mut Vec<(u64, u64)>) -> bool {
        if self
            .scanned_ms
            .is_none_or(|at| now_ms.abs_diff(at) >= SCAN_MS)
        {
            self.scanned_ms = Some(now_ms);
            self.scan(now_ms);
        }
        let from = now_ms.saturating_sub(RATE_SPAN_MS);
        output.retain(|(ts, _)| *ts > from);
        let forget = now_ms.saturating_sub(REMEMBER_MS);
        self.counted.retain(|_, ts| *ts > forget);
        let before = output.len();
        for tail in self.files.values_mut() {
            for line in tail.read_lines(READ_BUDGET).unwrap_or_default() {
                let Some((id, ts, tokens)) = reply(&line) else {
                    continue;
                };
                if self.counted.insert(id, ts).is_none() && ts > from {
                    output.push((ts, tokens));
                }
            }
        }
        output.len() > before
    }

    /// Follows the files written lately, keeping the place in those already followed.
    fn scan(&mut self, now_ms: u64) {
        let mut found = Vec::new();
        find(&self.dir, MAX_DEPTH, now_ms, &mut found);
        found.sort_unstable_by(|a, b| b.cmp(a));
        found.truncate(MAX_FOLLOWED);
        let mut files = BTreeMap::new();
        for (_, path) in found {
            let tail = self.files.remove(&path);
            let tail = tail.unwrap_or_else(|| Tail::from_end(path.clone(), REPLAY));
            files.insert(path, tail);
        }
        self.files = files;
    }
}

/// Puts into `out` the (modification time in ms, path) of each fresh agent transcript in
/// `dir` and in `depth` levels of folders below it. Symbolic links are not followed.
fn find(dir: &Path, depth: u8, now_ms: u64, out: &mut Vec<(u64, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() && depth > 0 {
            find(&entry.path(), depth - 1, now_ms, out);
        } else if kind.is_file()
            && let Some(at) = written_ms(&entry)
            && at.saturating_add(FRESH_MS) >= now_ms
        {
            out.push((at, entry.path()));
        }
    }
}

/// When the agent transcript at `entry` was last written; `None` for any other file.
fn written_ms(entry: &DirEntry) -> Option<u64> {
    let path = entry.path();
    let named = path.file_name()?.to_str()?.starts_with("agent-");
    if !named || path.extension()? != "jsonl" {
        return None;
    }
    let modified = entry.metadata().ok()?.modified().ok()?;
    let since = modified.duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since.as_millis()).ok()
}

/// The (`message.id`, `ts_ms`, output tokens) of a reply line. Its model, context and the
/// rest are the subagent's, not the session's, so nothing else is taken.
fn reply(line: &str) -> Option<(String, u64, u64)> {
    if line_type(line) != Some("assistant") {
        return None;
    }
    let v = parse(line).ok()?;
    let id = v.get_path(&["message", "id"])?.as_str()?.to_owned();
    let tokens = v.get_path(&["message", "usage", "output_tokens"]);
    let ts = v.get("timestamp").and_then(Value::as_str)?;
    Some((id, parse_iso_ms(ts)?, tokens?.as_u64()?))
}

#[cfg(test)]
mod tests;
