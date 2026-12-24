//! The logbook's file: one JSON object a line, `{"t":ms,"k":kind}` with `id` for a session and
//! `until` for a plan limit (docs/decisions/0188). A line that does not read as one is skipped.
//!
//! Must not know: sessions, the model, who writes.

use std::fmt::Write as _;
use std::fs::{self, OpenOptions, Permissions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

use super::MAX_BYTES;
use crate::events::valid_session_id;
use crate::paths::Paths;
use crate::sys::{open_for_read, write_atomic, write_atomic_unsynced};

/// What a trimmed file is cut down to, so that the next trim is some thousands of entries off.
const TRIMMED_BYTES: usize = 750_000;

/// What an entry says happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A session was seen for the first time.
    Arrived,
    /// A session started work.
    Working,
    /// A session began to wait for the person.
    Blocked,
    /// A session ended its turn and had not been looked at.
    Finished,
    /// A session was at rest.
    Idle,
    /// A session was stopped by a plan limit.
    Limited,
    /// A session's plan limit lifted and it did not go on.
    CutOff,
    /// A session's last request failed.
    Failed,
    /// A session ended.
    Left,
    /// A plan limit was hit.
    PlanLimit,
    /// ccworld opened.
    Opened,
    /// ccworld closed.
    Closed,
    /// ccworld was still open. [`read`] does not give it as an entry.
    Sign,
}

/// Each kind and its word in the file.
const WORDS: [(Kind, &str); 13] = [
    (Kind::Arrived, "arrived"),
    (Kind::Working, "working"),
    (Kind::Blocked, "blocked"),
    (Kind::Finished, "finished"),
    (Kind::Idle, "idle"),
    (Kind::Limited, "limited"),
    (Kind::CutOff, "cut-off"),
    (Kind::Failed, "failed"),
    (Kind::Left, "left"),
    (Kind::PlanLimit, "plan-limit"),
    (Kind::Opened, "opened"),
    (Kind::Closed, "closed"),
    (Kind::Sign, "open"),
];

impl Kind {
    /// Whether entries of this kind are about one session, and so carry its id.
    fn of_a_session(self) -> bool {
        !matches!(
            self,
            Kind::PlanLimit | Kind::Opened | Kind::Closed | Kind::Sign
        )
    }
}

/// One thing that happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// When, in milliseconds since the epoch.
    pub at_ms: u64,
    /// What.
    pub kind: Kind,
    /// Which session; `None` for what is not about one.
    pub id: Option<String>,
}

/// What [`read`] and [`super::Logbook::written`] give: a span of the logbook.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    /// The entries in the span: by time from [`read`], in the order they were written from
    /// [`super::Logbook::written`].
    pub entries: Vec<Entry>,
    /// The parts of the span, as (from, to) in milliseconds, in which ccworld was not open,
    /// as far as the file knows.
    pub closed: Vec<(u64, u64)>,
    /// For each plan limit in the span whose reset is known: when it was logged, and the reset
    /// time in seconds since the epoch.
    pub resets: Vec<(u64, u64)>,
}

/// Adds one line to `out`. `id` must have passed [`valid_session_id`], so needs no escaping.
pub(super) fn push(
    out: &mut String,
    at_ms: u64,
    kind: Kind,
    id: Option<&str>,
    until_s: Option<u64>,
) {
    let word = WORDS
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or("", |(_, w)| w);
    // Writing to a `String` cannot fail.
    write!(out, r#"{{"t":{at_ms},"k":"{word}""#).ok();
    if let Some(id) = id {
        write!(out, r#","id":"{id}""#).ok();
    }
    if let Some(until) = until_s {
        write!(out, r#","until":{until}"#).ok();
    }
    out.push_str("}\n");
}

/// The time `line` begins with and the rest of it between that and the closing brace, when
/// it is whole. Only lines as [`push`] writes them are read, so no JSON reader is needed.
fn split(line: &[u8]) -> Option<(u64, &str)> {
    let line = std::str::from_utf8(line).ok()?;
    let line = line.strip_prefix(r#"{"t":"#)?.strip_suffix('}')?;
    let (at, rest) = line.split_once(',')?;
    Some((at.parse().ok()?, rest))
}

/// The entry on `line`, with a plan limit's reset time.
fn parse(line: &[u8]) -> Option<(Entry, Option<u64>)> {
    let (at_ms, rest) = split(line)?;
    let (word, rest) = rest.strip_prefix(r#""k":""#)?.split_once('"')?;
    let kind = WORDS.iter().find(|(_, w)| *w == word)?.0;
    let (mut id, mut until_s) = (None, None);
    if let Some(text) = rest.strip_prefix(r#","id":""#) {
        id = Some(text.strip_suffix('"').filter(|id| valid_session_id(id))?);
    } else if let Some(text) = rest.strip_prefix(r#","until":"#) {
        until_s = Some(text.parse().ok()?);
    } else if !rest.is_empty() {
        return None;
    }
    if kind.of_a_session() != id.is_some() {
        return None;
    }
    let entry = Entry {
        at_ms,
        kind,
        id: id.map(str::to_owned),
    };
    Some((entry, until_s))
}

/// The time on `line`, also of a kind this version does not know.
fn time_of(line: &[u8]) -> Option<u64> {
    split(line).map(|(at_ms, _)| at_ms)
}

/// The file as read.
pub(super) struct Loaded {
    /// Its end, from the start of a line: all of it unless it grew past [`MAX_BYTES`].
    bytes: Vec<u8>,
    /// The whole file's length.
    pub(super) len: u64,
    /// Whether it ends in part of a line.
    pub(super) torn: bool,
}

impl Loaded {
    /// The lines that are whole: a last line with no newline is not one.
    fn lines(&self) -> impl Iterator<Item = &[u8]> {
        self.bytes
            .split_inclusive(|b| *b == b'\n')
            .filter_map(|line| line.strip_suffix(b"\n"))
    }

    /// The entries, in the order they were written, each with a plan limit's reset time.
    pub(super) fn entries(&self) -> impl Iterator<Item = (Entry, Option<u64>)> {
        self.lines().filter_map(parse)
    }

    /// Whether any line is from before `cutoff_ms`.
    pub(super) fn holds_older(&self, cutoff_ms: u64) -> bool {
        self.lines().filter_map(time_of).any(|t| t < cutoff_ms)
    }

    /// Replaces the file at `path` with its lines from `cutoff_ms` on, when `cut` only the
    /// newest [`TRIMMED_BYTES`] of them; the new length.
    pub(super) fn rewrite(
        &self,
        path: &Path,
        cutoff_ms: u64,
        cut: bool,
        synced: bool,
    ) -> io::Result<u64> {
        let kept: Vec<&[u8]> = self
            .lines()
            .filter(|line| time_of(line).is_some_and(|t| t >= cutoff_ms))
            .collect();
        let whole: usize = kept.iter().map(|line| line.len() + 1).sum();
        let room = if cut { TRIMMED_BYTES } else { usize::MAX };
        let mut over = whole.saturating_sub(room);
        let mut out = Vec::with_capacity(whole.min(room));
        for line in kept {
            if over > 0 {
                over = over.saturating_sub(line.len() + 1);
                continue;
            }
            out.extend_from_slice(line);
            out.push(b'\n');
        }
        if synced {
            write_atomic(path, &out, 0o600)?;
        } else {
            write_atomic_unsynced(path, &out, 0o600)?;
        }
        Ok(out.len() as u64)
    }
}

/// Refuses a `path` that is there and is not a file: opening a FIFO to write would block. A
/// file of another mode is closed to others.
fn check_file(path: &Path) -> io::Result<()> {
    match fs::metadata(path) {
        Ok(meta) if !meta.is_file() => Err(ErrorKind::InvalidInput.into()),
        Ok(meta) if meta.permissions().mode() & 0o777 != 0o600 => {
            fs::set_permissions(path, Permissions::from_mode(0o600))
        }
        Ok(_) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// The last [`MAX_BYTES`] and a little more of the file at `path`; empty when there is none.
fn tail(path: &Path) -> io::Result<Loaded> {
    let mut bytes = Vec::new();
    let mut len = 0;
    if let Some(mut file) = open_for_read(path)? {
        len = file.metadata()?.len();
        let skip = len.saturating_sub(MAX_BYTES);
        file.seek(SeekFrom::Start(skip))?;
        file.take(MAX_BYTES).read_to_end(&mut bytes)?;
        if skip > 0 {
            // The first line is cut by where the reading began.
            let cut = bytes.iter().position(|b| *b == b'\n');
            bytes.drain(..cut.map_or(bytes.len(), |at| at + 1));
        }
    }
    let torn = bytes.last().is_some_and(|b| *b != b'\n');
    Ok(Loaded { bytes, len, torn })
}

/// [`tail`] for the writer, which first makes sure of the file it will write.
pub(super) fn load(path: &Path) -> io::Result<Loaded> {
    check_file(path)?;
    tail(path)
}

/// Appends `lines` to the file at `path`, after a newline when it ends in part of a line; the
/// bytes written.
pub(super) fn append(path: &Path, lines: &str, torn: bool) -> io::Result<u64> {
    check_file(path)?;
    let mut file = OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .open(path)?;
    let mut written = 0;
    if torn {
        file.write_all(b"\n")?;
        written += 1;
    }
    file.write_all(lines.as_bytes())?;
    Ok(written + lines.len() as u64)
}

/// The parts of `from_ms..to_ms` in which ccworld was not open, from the entries in the order
/// they were written.
fn closed_spans(written: &[Entry], from_ms: u64, to_ms: u64) -> Vec<(u64, u64)> {
    let mut spans = Vec::new();
    let mut add = |from: u64, to: u64| {
        let (from, to) = (from.max(from_ms), to.min(to_ms));
        if from < to {
            spans.push((from, to));
        }
    };
    // Before the first line nothing is known.
    let Some(first) = written.first() else {
        add(from_ms, to_ms);
        return spans;
    };
    add(from_ms, first.at_ms);
    let mut alive = first.at_ms;
    for entry in written {
        match entry.kind {
            Kind::Opened => {
                add(alive, entry.at_ms);
                alive = entry.at_ms;
            }
            // Written at its own time, so it holds even after a clock stepped back.
            Kind::Sign | Kind::Closed => alive = entry.at_ms,
            // A session's state can have begun before the line was written.
            _ => alive = alive.max(entry.at_ms),
        }
    }
    if written.last().is_some_and(|e| e.kind == Kind::Closed) {
        add(alive, to_ms);
    }
    spans
}

/// The file at `path` from `from_ms` to `to_ms`, both included, the entries in the order they
/// were written. Takes no lock: a line being written is not yet whole and is skipped.
pub(super) fn read_written(path: &Path, from_ms: u64, to_ms: u64) -> io::Result<Reading> {
    let loaded = tail(path)?;
    let mut resets = Vec::new();
    let written: Vec<Entry> = loaded
        .entries()
        .map(|(entry, until_s)| {
            let at_ms = entry.at_ms;
            if let Some(until) = until_s.filter(|_| (from_ms..=to_ms).contains(&at_ms)) {
                resets.push((at_ms, until));
            }
            entry
        })
        .collect();
    let closed = closed_spans(&written, from_ms, to_ms);
    let entries = written
        .into_iter()
        .filter(|e| e.kind != Kind::Sign && (from_ms..=to_ms).contains(&e.at_ms))
        .collect();
    Ok(Reading {
        entries,
        closed,
        resets,
    })
}

/// The logbook from `from_ms` to `to_ms`, both included, by time.
pub fn read(paths: &Paths, from_ms: u64, to_ms: u64) -> io::Result<Reading> {
    let mut reading = read_written(&paths.logbook_file(), from_ms, to_ms)?;
    reading.entries.sort_by_key(|e| e.at_ms);
    Ok(reading)
}
