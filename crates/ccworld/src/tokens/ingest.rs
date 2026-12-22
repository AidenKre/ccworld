//! Reads Claude Code's transcripts into the token history: which files there are, which of
//! them changed, and how far each has been read, within a budget of bytes and time.
//!
//! [`Collector::cycle`] is one bounded pass over a listing and never takes the lock or writes
//! the history file; `pass` does that around it. Reading is never called from the drawing
//! thread: the worker's is the only caller.
//!
//! Must not know: the file format of the history, threads, pixels.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs::{self, Metadata};
use std::io::{self, ErrorKind};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::spend::Helper;
use super::{History, Labels, Ledger, Position};
use crate::claude::transcript::usage::ReplyReader;
use crate::jsonl::{MAX_LINE, Tail};

mod file_meta;
mod lines;
mod lister;
mod notes;
mod pass;
mod touched;
mod watch;
pub use file_meta::FileMeta;
use lister::Lister;
pub use lister::scan;
use pass::Disk;
pub use pass::{NewScratch, Pass, Settings};
pub use touched::Touched;
use watch::Watch;
pub use watch::{LINGER_MS, LiveSessions};

/// How long after its last write a file keeps its reader, in milliseconds. A reply's later
/// lines (its top-ups) arrive within a minute of the first, so ten leaves room.
pub const KEEP_MS: u64 = 600_000;

/// The least a pass may read from its first file, so that a budget smaller than one line
/// still gets a line: the longest line kept, and its newline.
const LINE_FLOOR: u64 = MAX_LINE as u64 + 1;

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
    /// The helper whose transcript it is, for a subagent's file.
    helper: Option<Helper>,
    /// The tools of the calls read lately, for their results.
    calls: lines::RecentCalls,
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
    /// The transcripts as the last pass listed them; `None` before the first.
    lister: Option<Lister>,
    /// The live sessions' files; `None` when nobody has said which sessions are live.
    watch: Option<Watch>,
    /// The last cycle read every file it was given to its end, so that a pass may look at
    /// the files that can have changed and no others.
    settled: bool,
    /// The sessions whose totals or labels may have changed since the snapshot last made.
    touched: Touched,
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
            lister: None,
            watch: None,
            settled: false,
            touched: Touched::All,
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
        // The new ledger may not hold the files as they are now.
        self.settled = false;
        self.disk.doubt = false;
        self.touched = Touched::All;
    }

    /// The sessions that may have changed since the last call, and none after it. A snapshot
    /// made from [`Collector::history`] right after need copy only these.
    pub fn take_touched(&mut self) -> Touched {
        std::mem::take(&mut self.touched)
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
        self.cycle_of(files, files.len(), true, budget, now_ms, clock)
    }

    /// [`Collector::cycle`] over `files`, of `found` transcripts in all; the ones not listed
    /// are as they were when last read. The files that are gone are looked for only if
    /// `prune`.
    fn cycle_of(
        &mut self,
        files: &[FileMeta],
        found: usize,
        prune: bool,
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
            (a.born_ms, a.mtime_ms)
                .cmp(&(b.born_ms, b.mtime_ms))
                .then_with(|| a.path().cmp(&b.path()))
        });
        let mut done = found.saturating_sub(todo.len());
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
        if cycle.reach == Reach::Whole {
            // Not while there is more to read: the next pass would copy the ids again.
            self.ledger.rest();
            if prune && self.forget_missing(files) {
                (cycle.dirty, cycle.reach) = (true, Reach::Pruned);
            }
        } else {
            self.ledger.pause();
        }
        self.live
            .retain(|_, live| now_ms.saturating_sub(live.written_ms) < KEEP_MS);
        self.settled = cycle.reach != Reach::Partial;
        cycle.progress = self.progress(found, done);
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
        let stamp = self.ledger.stamp(&file.path());
        stamp.is_some_and(|[ino, len, mtime_ms]| {
            ino != 0 && len == file.len && mtime_ms == file.mtime_ms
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
        // Listed files are told by folder and name: a set of their joined paths is a copy of the
        // whole listing, held while the first pass is at its largest.
        let listed: BTreeSet<(&Path, &OsStr)> = files.iter().map(FileMeta::parts).collect();
        let is_listed = |path: &Path| match (path.parent(), path.file_name()) {
            (Some(dir), Some(name)) => listed.contains(&(dir, name)),
            _ => false,
        };
        // Only a cursor the listing lacks is asked about: a stat of each of thousands of listed
        // files would cost a whole pass for nothing.
        let unlisted: BTreeSet<PathBuf> = self
            .ledger
            .paths()
            .filter(|path| !is_listed(path))
            .filter(|path| !matches!(stat(path), Err(e) if e.kind() == ErrorKind::NotFound))
            .map(Cow::into_owned)
            .collect();
        self.ledger
            .forget_missing_where(|path| is_listed(path) || unlisted.contains(path))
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
        let path = file.path();
        let Some(stat) = fs::metadata(&path).ok().filter(Metadata::is_file) else {
            self.live.remove(&path);
            return gone;
        };
        let held = self.ledger.position(&path).clone();
        let mut at = held.clone();
        // A replaced or shortened file starts over; its replies are known by their ids.
        if at.ino != 0 && (at.ino != stat.ino() || stat.len() < at.offset) {
            at = Position::default();
            self.live.remove(&path);
        }
        file.session().clone_into(&mut at.session);
        let live = self.live.entry(path.clone()).or_insert_with(|| Live {
            tail: if at.offset == 0 {
                Tail::new(path.clone())
            } else {
                Tail::resume(path.clone(), at.ino, at.offset)
            },
            reader: ReplyReader::new(file.subagent, at.stream),
            helper: file.subagent.then(|| lines::helper(&path)),
            calls: lines::RecentCalls::default(),
            written_ms: file.mtime_ms,
        });
        live.written_ms = file.mtime_ms;
        let (mut bytes, mut counted, mut failed) = (0, false, false);
        loop {
            let before = live.tail.offset();
            let read = live.tail.each_line(left - bytes, &mut |_, line| {
                let mut into = lines::Into {
                    history: &mut self.history,
                    ledger: &mut self.ledger,
                    looked_in: &mut self.looked_in,
                    find_repos: self.find_repos,
                    path: &path,
                };
                counted |= lines::take(
                    &mut into,
                    file,
                    &mut live.reader,
                    &mut at.started,
                    live.helper.as_ref(),
                    &mut live.calls,
                    line,
                );
            });
            let moved = live.tail.offset().saturating_sub(before);
            bytes += moved;
            if read.is_err() {
                failed = true;
                break;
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
            self.live.remove(&path);
        }
        let changed = at != held;
        // Every change to the history by this file goes to its session, whatever the line. A
        // file cut shorter in place is read again from its start and may end before the reader
        // stood, so a reply is counted while no bytes are.
        if bytes > 0 || counted {
            self.touched.mark(file.session());
        }
        *self.ledger.position(&path) = at;
        Read {
            bytes,
            counted,
            changed,
            finished,
        }
    }
}

#[cfg(test)]
mod fields_tests;
#[cfg(test)]
mod order_tests;
#[cfg(test)]
mod spend_tests;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod tool_tests;
