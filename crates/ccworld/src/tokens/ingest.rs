//! Reads Claude Code's transcripts into the token history: which files there are, which of
//! them changed, and how far each has been read, within a budget of bytes and time.
//!
//! [`Collector::cycle`] is one bounded pass over a listing and never takes the lock or writes
//! the history file; `pass` does that around it. Reading is never called from the drawing
//! thread: the worker's is the only caller.
//!
//! Must not know: the file format of the history, threads, pixels.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, DirEntry, Metadata};
use std::io::{self, ErrorKind};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use super::{History, Labels, Ledger, Position, count, count_compaction};
use crate::claude::transcript::all_agent_files;
use crate::claude::transcript::usage::{ReplyReader, compaction};
use crate::jsonl::{MAX_LINE, Tail};

mod notes;
mod pass;
use notes::{note_folder, note_repo};
use pass::Disk;
pub use pass::{Pass, Settings};

/// How long after its last write a file keeps its reader, in milliseconds. A reply's later
/// lines (its top-ups) arrive within a minute of the first, so ten leaves room.
pub const KEEP_MS: u64 = 600_000;

/// The least a pass may read from its first file, so that a budget smaller than one line
/// still gets a line: the longest line kept, and its newline.
const LINE_FLOOR: u64 = MAX_LINE as u64 + 1;

/// One transcript file as the last listing found it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMeta {
    /// Where it is.
    pub path: PathBuf,
    /// The session it belongs to: the file's name, or for a subagent's file the session's
    /// folder.
    pub session: String,
    /// It is a subagent's own file.
    pub subagent: bool,
    /// Its length in bytes.
    pub len: u64,
    /// Its modification time, in milliseconds since the epoch.
    pub mtime_ms: u64,
    /// When it was created, in milliseconds since the epoch; its modification time where the
    /// file system does not say.
    pub born_ms: u64,
}

/// What one pass may read: it stops starting files once either is used up. A pass always reads
/// at least one line, however small these are.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    /// Bytes to read.
    pub bytes: u64,
    /// The clock reading, in milliseconds since the epoch, after which no file is started.
    pub until_ms: u64,
}

/// Where reading stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// There are no transcripts and nothing in the history.
    NoData,
    /// `done` of `found` transcripts are up to date. A file that cannot be read counts as done.
    Reading {
        /// Files up to date.
        done: usize,
        /// Files found.
        found: usize,
    },
    /// Every transcript found is up to date.
    Ready,
}

/// What a [`Collector::cycle`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cycle {
    /// How far reading has got.
    pub progress: Progress,
    /// Totals changed: the table has something new to show.
    pub totals_changed: bool,
    /// Something must be saved: totals, positions or ids changed.
    pub dirty: bool,
    /// How much of the listing the pass got through.
    pub reach: Reach,
}

/// How much of a listing a pass got through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// The budget ran out before every changed file was read to its end.
    Partial,
    /// Every changed file was read to its end, so the pass saw the whole listing.
    Whole,
    /// As `Whole`, and the files that are gone were forgotten.
    Pruned,
}

/// The reader of a recently written file, kept between passes so that a later line of a reply
/// can top it up.
struct Live {
    tail: Tail,
    reader: ReplyReader,
    /// The file's modification time at the last read.
    written_ms: u64,
}

/// How a read of one file ended.
struct Read {
    bytes: u64,
    counted: bool,
    changed: bool,
    /// Read to the end, or cannot be read at all: nothing more to do until it changes.
    finished: bool,
}

/// The history, the ledger and the readers: everything a pass over the transcripts changes.
pub struct Collector {
    history: History,
    ledger: Ledger,
    live: BTreeMap<PathBuf, Live>,
    disk: Disk,
    /// How far the last cycle got; `None` before the first.
    last: Option<Progress>,
    /// The labels of the live sessions, given to the history at every pass.
    wanted: Labels,
    /// The working directory each session's repository was last looked for in, so that a
    /// directory is looked up once, not at every reply. Never saved.
    looked_in: BTreeMap<String, String>,
    /// Whether to look for repositories at all. Off for a caller with little time: the look
    /// walks parent directories, which can stall on a dead network mount.
    find_repos: bool,
}

impl Collector {
    /// A collector that starts from `history` and `ledger`, as loaded.
    pub fn new(history: History, ledger: Ledger) -> Collector {
        Collector {
            history,
            ledger,
            live: BTreeMap::new(),
            disk: Disk::default(),
            last: None,
            wanted: Labels::new(),
            looked_in: BTreeMap::new(),
            find_repos: true,
        }
    }

    /// Sets whether replies lead to a search for the repository of their working directory
    /// (on by default). Off, the names held stay as they are and no directory is touched.
    pub fn find_repos(&mut self, on: bool) {
        self.find_repos = on;
    }

    /// How far the last cycle got, for a pass that failed after it; `None` before the first.
    pub fn progress_now(&self) -> Option<Progress> {
        self.last
    }

    /// The totals so far.
    pub fn history(&self) -> &History {
        &self.history
    }

    /// The ledger, for saving.
    pub fn ledger(&self) -> &Ledger {
        &self.ledger
    }

    /// Replaces what is held with `history` and `ledger`, as another writer saved them, and
    /// drops the readers: their places are ahead of the ledger's now.
    pub fn replace(&mut self, history: History, ledger: Ledger) {
        self.history = history;
        self.ledger = ledger;
        self.live.clear();
    }

    /// Reads what is new in `files` within `budget`, oldest files first, then, when every
    /// changed file was read to its end, forgets the files that are gone. The forgetting comes
    /// after the reading: a copy of a gone file holds the same replies, and they must be
    /// found in its cursor before it goes. `now_ms` is the time of the pass and `clock` reads
    /// the time again between files. A file unchanged since it was read to its end is not
    /// opened.
    pub fn cycle(
        &mut self,
        files: &[FileMeta],
        budget: &Budget,
        now_ms: u64,
        clock: &dyn Fn() -> u64,
    ) -> Cycle {
        let mut todo: Vec<&FileMeta> = files.iter().filter(|f| !self.current(f)).collect();
        // A fork or a resumed session starts as a copy of its original's replies, and a reply
        // is credited to the first file read that holds it. Live reading credits the original,
        // which was written first, so reading must meet the original first too: by creation
        // time, not by the time of the last write, which is later for whichever was used last.
        todo.sort_by(|a, b| {
            (a.born_ms, a.mtime_ms, &a.path).cmp(&(b.born_ms, b.mtime_ms, &b.path))
        });
        let mut done = files.len() - todo.len();
        let mut cycle = Cycle {
            progress: Progress::NoData,
            totals_changed: false,
            dirty: false,
            reach: Reach::Whole,
        };
        let mut used = 0;
        for file in todo {
            if used > 0 && (used >= budget.bytes || clock() >= budget.until_ms) {
                cycle.reach = Reach::Partial;
                break;
            }
            let left = if used == 0 {
                budget.bytes.max(LINE_FLOOR)
            } else {
                budget.bytes - used
            };
            let read = self.read_file(file, left, budget.until_ms, now_ms, clock);
            used += read.bytes;
            cycle.totals_changed |= read.counted;
            cycle.dirty |= read.changed;
            if read.finished {
                done += 1;
            } else {
                cycle.reach = Reach::Partial;
            }
        }
        if cycle.reach == Reach::Whole && self.forget_missing(files) {
            cycle.dirty = true;
            cycle.reach = Reach::Pruned;
        }
        self.live
            .retain(|_, live| now_ms.saturating_sub(live.written_ms) < KEEP_MS);
        cycle.progress = self.progress(files.len(), done);
        self.last = Some(cycle.progress);
        if cycle.progress == Progress::Ready && !self.history.backfill_done {
            self.history.backfill_done = true;
            cycle.totals_changed = true;
            cycle.dirty = true;
        }
        cycle
    }

    fn progress(&self, found: usize, done: usize) -> Progress {
        if found == 0 && self.history.sessions.is_empty() {
            Progress::NoData
        } else if done < found {
            Progress::Reading { done, found }
        } else {
            Progress::Ready
        }
    }

    /// Whether `file` is as it was when last read to its end.
    fn current(&self, file: &FileMeta) -> bool {
        self.ledger.cursors().get(&file.path).is_some_and(|c| {
            c.at.ino != 0 && c.at.len == file.len && c.at.mtime_ms == file.mtime_ms
        })
    }

    /// Drops the cursors of files that are gone. A file missing from the listing is kept
    /// unless asking for it says it does not exist: a listing that failed in part, a folder
    /// that cannot be entered or a volume that is not mounted must not make the ids of its
    /// files forgotten, or their replies would be counted again. Whether any went.
    fn forget_missing(&mut self, files: &[FileMeta]) -> bool {
        self.forget_missing_with(files, &|path| fs::metadata(path).map(|_| ()))
    }

    /// [`Collector::forget_missing`] asking `stat` about a path, so that a test can count the
    /// questions.
    fn forget_missing_with(
        &mut self,
        files: &[FileMeta],
        stat: &dyn Fn(&Path) -> io::Result<()>,
    ) -> bool {
        let mut present: BTreeSet<PathBuf> = files.iter().map(|f| f.path.clone()).collect();
        // Only a cursor the listing lacks is asked about: a stat of each of thousands of listed
        // files would cost a whole pass for nothing.
        let unlisted: Vec<PathBuf> = self
            .ledger
            .cursors()
            .keys()
            .filter(|path| !present.contains(*path))
            .filter(|path| !matches!(stat(path), Err(e) if e.kind() == ErrorKind::NotFound))
            .cloned()
            .collect();
        present.extend(unlisted);
        let before = self.ledger.cursors().len();
        self.ledger.forget_missing(&present);
        self.ledger.cursors().len() != before
    }

    /// Reads `file` from where it was left, at most `left` bytes and until the clock says
    /// `until_ms`.
    fn read_file(
        &mut self,
        file: &FileMeta,
        left: u64,
        until_ms: u64,
        now_ms: u64,
        clock: &dyn Fn() -> u64,
    ) -> Read {
        let gone = Read {
            bytes: 0,
            counted: false,
            changed: false,
            finished: true,
        };
        let Some(stat) = fs::metadata(&file.path).ok().filter(Metadata::is_file) else {
            self.live.remove(&file.path);
            return gone;
        };
        let held = self.ledger.position(&file.path).clone();
        let mut at = held.clone();
        // A replaced or shortened file starts over; its replies are known by their ids.
        if at.ino != 0 && (at.ino != stat.ino() || stat.len() < at.offset) {
            at = Position::default();
            self.live.remove(&file.path);
        }
        at.session.clone_from(&file.session);
        let live = self.live.entry(file.path.clone()).or_insert_with(|| Live {
            tail: if at.offset == 0 {
                Tail::new(file.path.clone())
            } else {
                Tail::resume(file.path.clone(), at.ino, at.offset)
            },
            reader: ReplyReader::new(file.subagent, at.stream),
            written_ms: file.mtime_ms,
        });
        live.written_ms = file.mtime_ms;
        let (mut bytes, mut counted, mut failed) = (0, false, false);
        loop {
            let before = live.tail.offset();
            let Ok(lines) = live.tail.read_lines(left - bytes) else {
                failed = true;
                break;
            };
            let moved = live.tail.offset().saturating_sub(before);
            bytes += moved;
            for line in lines {
                let Some(reply) = live.reader.line(&line) else {
                    if let Some(mark) = compaction(&line) {
                        counted |= count_compaction(
                            &mut self.history,
                            &mut self.ledger,
                            &file.path,
                            &file.session,
                            &mark,
                        );
                    }
                    continue;
                };
                let admitted = count(
                    &mut self.history,
                    &mut self.ledger,
                    &file.path,
                    &file.session,
                    &reply,
                );
                if let (true, Some(folder)) = (admitted, reply.cwd_folder) {
                    note_folder(&mut self.history, &file.session, folder);
                }
                if let (true, true, Some(cwd)) = (admitted, self.find_repos, reply.cwd) {
                    note_repo(&mut self.history, &mut self.looked_in, &file.session, cwd);
                }
                counted |= admitted;
            }
            if moved == 0 || live.tail.offset() >= file.len || bytes >= left || clock() >= until_ms
            {
                break;
            }
        }
        let read_to_end = !failed && live.tail.ino().is_some() && live.tail.offset() >= file.len;
        if let Some(ino) = live.tail.ino() {
            at.ino = ino;
            at.offset = live.tail.committed_offset();
            at.stream = live.reader.state();
        }
        // Saved only now: a file read part way must look changed at the next listing.
        if read_to_end {
            at.len = file.len;
            at.mtime_ms = file.mtime_ms;
        }
        let finished = failed || read_to_end || live.tail.ino().is_none();
        if now_ms.saturating_sub(file.mtime_ms) >= KEEP_MS {
            self.live.remove(&file.path);
        }
        let changed = at != held;
        *self.ledger.position(&file.path) = at;
        Read {
            bytes,
            counted,
            changed,
            finished,
        }
    }
}

/// Lists every transcript under `projects`: `<project>/<session>.jsonl` and the agent files
/// below `<project>/<session>/subagents`, found from the folders so that a subagent's file
/// whose session file is gone is still read. A folder that cannot be read lists nothing.
pub fn scan(projects: &Path) -> Vec<FileMeta> {
    let mut out = Vec::new();
    let Ok(projects) = fs::read_dir(projects) else {
        return out;
    };
    for project in projects.flatten() {
        let Ok(entries) = fs::read_dir(project.path()) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_file() {
                out.extend(main_file(&entry));
            } else if kind.is_dir() {
                out.extend(agent_files(&entry.path()));
            }
        }
    }
    out
}

/// The file at `entry` if it is a session's own transcript.
fn main_file(entry: &DirEntry) -> Option<FileMeta> {
    let path = entry.path();
    if path.extension()? != "jsonl" {
        return None;
    }
    let session = path.file_stem()?.to_str()?.to_owned();
    let meta = entry.metadata().ok()?;
    Some(FileMeta {
        path,
        session,
        subagent: false,
        len: meta.len(),
        mtime_ms: mtime_ms(&meta)?,
        born_ms: born_ms(&meta)?,
    })
}

/// The agent files of the session whose folder is `folder`.
fn agent_files(folder: &Path) -> Vec<FileMeta> {
    let Some(session) = folder.file_name().and_then(|n| n.to_str()) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    all_agent_files(&folder.join("subagents"), &mut found);
    found
        .into_iter()
        .map(|(path, mtime_ms, len)| {
            let born_ms = fs::metadata(&path)
                .ok()
                .and_then(|m| born_ms(&m))
                .unwrap_or(mtime_ms);
            FileMeta {
                path,
                session: session.to_owned(),
                subagent: true,
                len,
                mtime_ms,
                born_ms,
            }
        })
        .collect()
}

/// When `meta`'s file was created, in milliseconds since the epoch, or its modification time
/// where the file system does not keep one.
fn born_ms(meta: &Metadata) -> Option<u64> {
    let born = meta
        .created()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| u64::try_from(d.as_millis()).ok());
    born.or_else(|| mtime_ms(meta))
}

/// The modification time of `meta`, in milliseconds since the epoch.
fn mtime_ms(meta: &Metadata) -> Option<u64> {
    let since = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since.as_millis()).ok()
}

#[cfg(test)]
mod fields_tests;
#[cfg(test)]
mod order_tests;
#[cfg(test)]
pub(crate) mod tests;
