//! Follows the transcripts of one session's subagents for the output they write: the
//! `agent-*.jsonl` files under `<transcript without .jsonl>/subagents/`, a workflow's two
//! folders further down. A session can leave thousands of them behind, so only those written
//! lately are read.
//!
//! Must not know: state rules, pixels, the session's own facts.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs::{self, DirEntry};
use std::path::{Path, PathBuf};

use ccworld_json::{Value, parse};

use super::rate::{self, Counted};
use super::tree::{Rules, Seen, Tree, times};
use super::{READ_BUDGET, line_type};
use crate::clock::parse_iso_ms;
use crate::jsonl::Tail;

/// Milliseconds between looks through the folder: each costs a `stat` per file in it.
const SCAN_MS: u64 = 5_000;
/// A file not written for this long is not newly followed. Longer than the rate's span, so
/// nothing already in such a file could still count.
const FRESH_MS: u64 = 60_000;
/// A file already followed is dropped only once it has been quiet this long. Nothing is written
/// while a reply is generated, and its line must arrive on the same tail to count as new.
const KEPT_MS: u64 = 600_000;
/// The most files followed at once; the latest written win.
const MAX_FOLLOWED: usize = 32;
/// Folders looked into below `subagents`: `workflows/<run>/`.
const MAX_DEPTH: u8 = 2;
/// Bytes of each file replayed when it is first followed.
const REPLAY: u64 = 1 << 20;

/// The folder of the subagent transcripts of the session whose own transcript is
/// `transcript`: `<transcript without .jsonl>/subagents`. It may not exist.
pub fn subagents_dir(transcript: &Path) -> PathBuf {
    transcript.with_extension("").join("subagents")
}

/// Hands `take` every agent transcript in `dir`, a [`subagents_dir`], and in the folders
/// Claude Code makes below it, however old and however many, in no order. Symbolic links are
/// not followed; what cannot be read is left out.
pub fn all_agent_files(dir: &Path, take: &mut dyn FnMut(Seen)) {
    walk(dir, MAX_DEPTH, take);
}

/// What the tree follows below a `subagents` folder: agent transcripts, down to `MAX_DEPTH`
/// folders.
pub const AGENT_RULES: Rules = Rules {
    file: |_, name| is_agent_file(name),
    dir: |level, _| level < MAX_DEPTH,
    link: |_, _| false,
    sole: |_| None,
};

/// Whether `name` is the name of an agent transcript.
pub fn is_agent_file(name: &str) -> bool {
    name.starts_with("agent-") && Path::new(name).extension().is_some_and(|e| e == "jsonl")
}

/// The followed subagent transcripts of one session.
pub(super) struct Subagents {
    /// The `subagents` folder, which may not exist, as last looked through.
    tree: Tree,
    /// When the folder was last looked through.
    scanned_ms: Option<u64>,
    /// The files followed now.
    files: BTreeMap<PathBuf, Tail>,
    /// Followed files that newer ones pushed past [`MAX_FOLLOWED`], each with its last known
    /// modification time, so that a reply landing later is read from where the file was left.
    parked: BTreeMap<PathBuf, (u64, Tail)>,
    /// The replies the rate has taken.
    counted: Counted,
}

impl Subagents {
    /// Those of the session whose own transcript is `transcript`.
    pub(super) fn beside(transcript: &Path) -> Subagents {
        Subagents {
            tree: Tree::new(subagents_dir(transcript), AGENT_RULES),
            scanned_ms: None,
            files: BTreeMap::new(),
            parked: BTreeMap::new(),
            counted: Counted::new(),
        }
    }

    /// Adds to `samples` what [`rate::count`] takes of each reply newly read, and drops the
    /// samples that have left the rate's span; true when one was added. A file whose read
    /// fails adds only the replies read before the failure. `followed` says the last poll was
    /// recent enough for new lines to count as just written.
    ///
    /// `written_ms` is raised to the newest time a transcript the folder is looked through for
    /// was written, however long ago: a modification time, so no file is opened for it.
    pub(super) fn poll(
        &mut self,
        now_ms: u64,
        followed: bool,
        samples: &mut Vec<(u64, u64)>,
        written_ms: &mut Option<u64>,
    ) -> bool {
        if self
            .scanned_ms
            .is_none_or(|at| now_ms.abs_diff(at) >= SCAN_MS)
        {
            self.scanned_ms = Some(now_ms);
            self.scan(now_ms, written_ms);
        }
        rate::forget(&mut self.counted, samples, now_ms);
        let mut added = false;
        for tail in self.files.values_mut() {
            let arrived = followed && tail.has_read();
            // An unreadable file is tried again at the next poll.
            tail.each_line(READ_BUDGET, &mut |_, line| {
                if let Some((id, ts, tokens)) = reply(line) {
                    let said = (Some(id), ts, tokens);
                    added |= rate::count(&mut self.counted, samples, said, arrived, now_ms);
                }
            })
            .ok();
        }
        added
    }

    /// Follows the files written lately and those followed that have not been quiet long,
    /// keeping the place in those already followed.
    fn scan(&mut self, now_ms: u64, written_ms: &mut Option<u64>) {
        let mut seen = Vec::new();
        // Anything quieter than a followed file may be kept is never followed, so the tree
        // passes on no other.
        let newest = Cell::new(*written_ms);
        let wanted = |at: u64| {
            newest.set(newest.get().max(Some(at)));
            at.saturating_add(KEPT_MS) >= now_ms
        };
        self.tree.look(now_ms, false, &wanted, &mut seen);
        *written_ms = newest.get();
        let mut found = Vec::new();
        for Seen { path, at_ms, .. } in seen {
            let quiet = if self.files.contains_key(&path) {
                KEPT_MS
            } else {
                FRESH_MS
            };
            if at_ms.saturating_add(quiet) >= now_ms {
                found.push((at_ms, path));
            }
        }
        found.sort_unstable_by(|a, b| b.cmp(a));
        let crowded = found.split_off(found.len().min(MAX_FOLLOWED));
        let mut files = BTreeMap::new();
        for (_, path) in found {
            let parked = || self.parked.remove(&path).map(|(_, tail)| tail);
            let tail = self.files.remove(&path).or_else(parked);
            let tail = tail.unwrap_or_else(|| Tail::from_end(path.clone(), REPLAY));
            files.insert(path, tail);
        }
        for (at_ms, path) in crowded {
            if let Some(tail) = self.files.remove(&path) {
                self.parked.insert(path, (at_ms, tail));
            }
        }
        self.parked
            .retain(|_, (at_ms, _)| at_ms.saturating_add(KEPT_MS) >= now_ms);
        self.files = files;
    }
}

/// Gives `take` each agent transcript in `dir` and in `depth` levels of folders below it.
/// Symbolic links are not followed.
fn walk(dir: &Path, depth: u8, take: &mut dyn FnMut(Seen)) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() && depth > 0 {
            walk(&entry.path(), depth - 1, take);
        } else if kind.is_file()
            && let Some(seen) = written(&entry)
        {
            take(seen);
        }
    }
}

/// The agent transcript at `entry`, with its times as the tree gives them; `None` for any
/// other file.
fn written(entry: &DirEntry) -> Option<Seen> {
    if !is_agent_file(entry.file_name().to_str()?) {
        return None;
    }
    let meta = entry.metadata().ok()?;
    let (at_ms, born_ms) = times(&meta)?;
    Some(Seen {
        path: entry.path(),
        at_ms,
        len: meta.len(),
        born_ms,
    })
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
