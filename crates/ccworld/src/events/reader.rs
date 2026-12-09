//! `EventReader`: lists, stats and tails the event files from saved offsets and returns lines
//! ordered by (ts, append order); `prune_dir` keeps the directory bounded.
//!
//! Must not know: Claude Code's hook JSON, or where the state directory is.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, Metadata};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use super::{EventLine, MAX_LINE, decode, rotated_name, valid_session_id};
use crate::debug::{self, Level};
use crate::jsonl::Tail;
use crate::jsonl::trace::{bad_line, read_result};

/// The directory is listed at most once per this many milliseconds.
pub const DISCOVER_MS: u64 = 1_000;

/// A file of a session that is not live is read only while its last change is at most this
/// many milliseconds old.
pub const RECENT_MS: u64 = 600_000;

/// The most bytes read from one file in one poll; the rest waits for the next poll.
pub const READ_CAP: u64 = 4 * 1024 * 1024;

/// One followed file and its last modification time, in ms since the epoch.
struct Followed {
    tail: Tail,
    mtime_ms: u64,
    /// The kind of the read error the last poll met, so it is told to the log once.
    failing: Option<ErrorKind>,
}

/// Follows every `<id>.jsonl` in one directory and hands out the new events.
pub struct EventReader {
    dir: PathBuf,
    tails: BTreeMap<String, Followed>,
    replay: u64,
    last_scan_ms: Option<u64>,
    listed: bool,
    seq: u64,
}

impl EventReader {
    /// A reader of `dir` that has read nothing yet. Files found by the first successful
    /// listing are read from their last `replay_bytes` bytes; files that appear later from
    /// their start.
    pub fn new(dir: PathBuf, replay_bytes: u64) -> EventReader {
        EventReader {
            dir,
            tails: BTreeMap::new(),
            replay: replay_bytes,
            last_scan_ms: None,
            listed: false,
            seq: 0,
        }
    }

    /// The events appended since the last poll, sorted by (`ts_ms`, `seq`).
    ///
    /// The directory is listed on the first poll, then once at least [`DISCOVER_MS`] have
    /// passed (or the clock went back). Each line gets the next `seq` in file order. Only the
    /// files of sessions in `live`, or modified at most [`RECENT_MS`] before `now_ms`, are read,
    /// at most [`READ_CAP`] bytes each. A line that does not decode, or names another session
    /// than its file, is skipped. A file renamed to `<id>.jsonl.1` has its unread end read
    /// first. A session with neither `<id>.jsonl` nor `<id>.jsonl.1` left is forgotten.
    pub fn poll(&mut self, now_ms: u64, live: &BTreeSet<String>) -> Vec<EventLine> {
        let due = self
            .last_scan_ms
            .is_none_or(|last| now_ms < last || now_ms - last >= DISCOVER_MS);
        if due {
            self.discover();
            self.last_scan_ms = Some(now_ms);
        }
        let mut out = Vec::new();
        for (id, followed) in &mut self.tails {
            let age = now_ms.saturating_sub(followed.mtime_ms);
            if !live.contains(id) && age > RECENT_MS {
                continue;
            }
            // An unreadable file is tried again at the next poll.
            let read = followed.tail.read_lines(READ_CAP);
            read_result("events", followed.tail.path(), &mut followed.failing, &read);
            let Ok(lines) = read else {
                continue;
            };
            let first = followed
                .tail
                .lines_read()
                .saturating_sub(lines.len() as u64);
            for (n, line) in (first + 1..).zip(lines) {
                let event = parse(&line);
                let kind = event_problem(&line, event.as_ref(), id);
                if let Some(kind) = kind.filter(|_| debug::enabled(Level::Warn)) {
                    bad_line("events", followed.tail.path(), n, kind);
                }
                let Some(mut event) = event.filter(|_| kind.is_none()) else {
                    continue;
                };
                event.seq = self.seq;
                self.seq += 1;
                out.push(event);
            }
        }
        out.sort_by_key(|e| (e.ts_ms, e.seq));
        out
    }

    /// How many files are followed.
    pub fn tracked(&self) -> usize {
        self.tails.len()
    }

    /// Lists the directory and hands the regular `<valid id>.jsonl` files to [`Self::adopt`].
    /// A directory that cannot be listed changes nothing, so a passing error never makes a
    /// file be read again from its start, nor costs the replay window.
    fn discover(&mut self) {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        let first = !self.listed;
        self.listed = true;
        let found = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let id = name
                    .strip_suffix(".jsonl")
                    .filter(|id| valid_session_id(id))?;
                let meta = entry.metadata().ok().filter(Metadata::is_file)?;
                Some((id.to_string(), entry.path(), mtime_ms(&meta)))
            })
            .collect();
        self.adopt(found, first);
    }

    /// Takes one listing's `(id, path, mtime_ms)` files: follows the new ones (from the replay
    /// window when `first`), refreshes the modification times of the rest, and forgets
    /// sessions with neither `<id>.jsonl` nor `<id>.jsonl.1` on disk.
    fn adopt(&mut self, found: Vec<(String, PathBuf, u64)>, first: bool) {
        let seen: BTreeSet<String> = found.iter().map(|(id, ..)| id.clone()).collect();
        for (id, path, mtime_ms) in found {
            if let Some(followed) = self.tails.get_mut(&id) {
                followed.mtime_ms = mtime_ms;
                continue;
            }
            let tail = if first {
                Tail::from_end(path, self.replay)
            } else {
                Tail::new(path)
            };
            let tail = tail.rotated_to(self.dir.join(rotated_name(&id)));
            self.tails.insert(
                id,
                Followed {
                    tail,
                    mtime_ms,
                    failing: None,
                },
            );
        }
        // A readdir racing the hook's rename may list neither name, and a file between its
        // rename to `.1` and the next create has only the `.1`. Either way the tail must stay to
        // drain the old file's unread end. The rename is atomic, so a stat taken after the
        // listing finds one of the two names.
        let dir = &self.dir;
        self.tails.retain(|id, followed| {
            seen.contains(id) || followed.tail.exists() || dir.join(rotated_name(id)).is_file()
        });
    }
}

/// `line` decoded, unless it is too long to be one [`super::encode`] wrote.
fn parse(line: &str) -> Option<EventLine> {
    if line.len() >= MAX_LINE {
        return None;
    }
    decode(line)
}

/// What is wrong with an event file's `line`, which decoded to `event` (or did not): too long,
/// not an event, or the event of another session than the file's `id`.
fn event_problem(line: &str, event: Option<&EventLine>, id: &str) -> Option<&'static str> {
    match event {
        None if line.trim().is_empty() => None,
        None if line.len() >= MAX_LINE => Some("too_long"),
        None => Some("undecodable"),
        Some(e) if e.session_id != id => Some("other_session"),
        Some(_) => None,
    }
}

/// The modification time of `meta` in ms since the epoch; 0 when unknown.
fn mtime_ms(meta: &Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| u64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

/// What [`prune_dir`] may delete and how much of a directory one call may touch.
#[derive(Clone, Copy, Debug)]
pub struct PruneRule<'a> {
    /// Session ids whose files are never deleted.
    pub keep: &'a BTreeSet<String>,
    /// A file untouched for longer than this many milliseconds is deleted.
    pub max_age_ms: u64,
    /// Session ids whose files get `live_max_age_ms` in place of `max_age_ms`.
    pub live: &'a BTreeSet<String>,
    /// The age past which a file of a `live` session is deleted all the same.
    pub live_max_age_ms: u64,
    /// The most files one call stats or deletes.
    pub max_entries: usize,
}

/// Deletes the regular files `<id>.jsonl`, `<id>.jsonl.1`, `<id>.json` and `<id>.*.tmp` in
/// `dir` last modified more than the rule's age before `now_ms`, for valid ids not in
/// `rule.keep`, and returns how many it deleted.
///
/// Every name is listed, but at most `rule.max_entries` files are stat-ed or deleted per
/// call: in name order, from position `offset` modulo their count, wrapping. Callers pass a
/// clock reading as `offset`, so repeated calls reach every file however many young ones
/// sit in front. Other names, links and directories are never touched. A file that cannot
/// be deleted is skipped. Only a directory that cannot be listed is an error.
pub fn prune_dir(dir: &Path, rule: &PruneRule, now_ms: u64, offset: u64) -> io::Result<usize> {
    let mut names: Vec<(String, String)> = fs::read_dir(dir)?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let id = prunable_id(&name)?.to_owned();
            (!rule.keep.contains(&id)).then_some((name, id))
        })
        .collect();
    names.sort_unstable();
    let count = names.len() as u64;
    let Some(start) = offset.checked_rem(count) else {
        return Ok(0);
    };
    let start = usize::try_from(start).unwrap_or(0);
    let mut removed = 0;
    for (name, id) in names
        .iter()
        .cycle()
        .skip(start)
        .take(rule.max_entries.min(names.len()))
    {
        let path = dir.join(name);
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let max_age = if rule.live.contains(id) {
            rule.live_max_age_ms
        } else {
            rule.max_age_ms
        };
        if !meta.is_file() || now_ms.saturating_sub(mtime_ms(&meta)) <= max_age {
            continue;
        }
        // A failure means another pruner got there first or the file is not ours to delete;
        // neither should stop the rest.
        if fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

/// The session id of a name `prune_dir` may delete.
fn prunable_id(name: &str) -> Option<&str> {
    let id = if let Some(stem) = name.strip_suffix(".tmp") {
        stem.split('.').next()
    } else {
        name.strip_suffix(".jsonl.1")
            .or_else(|| name.strip_suffix(".jsonl"))
            .or_else(|| name.strip_suffix(".json"))
    };
    id.filter(|id| valid_session_id(id))
}

#[cfg(test)]
mod tests;
