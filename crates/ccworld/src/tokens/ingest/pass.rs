//! One locked pass: list the transcripts, take the history file's lock, adopt what another
//! writer saved, read, fold and save.
//!
//! Must not know: threads, pixels, how the history file is encoded.

use std::io::{self, ErrorKind};
use std::path::Path;

use super::{Budget, Collector, FileMeta, Progress, Reach, scan};
use crate::claude::tokens_file::{self, Loaded, Stamp};
use crate::paths::Paths;
use crate::tokens::{FOLD_LOOKUPS, History, Labels, Ledger, TryOffsetAt};

/// Where a pass looks and writes.
pub struct Settings<'a> {
    /// The directories of Claude Code and of ccworld.
    pub paths: &'a Paths,
    /// The user id that must own the state directory.
    pub uid: u32,
    /// How long to wait for the lock, in milliseconds; 0 tries once.
    pub lock_wait_ms: u64,
    /// The least time between two saves, in milliseconds. The file is rewritten whole, and
    /// one live session changes it every few seconds. A save is also made at the first pass
    /// that has something, and when the first reading of the transcripts ends.
    pub save_every_ms: u64,
    /// Whether to read the transcripts when the history is not yet marked as read in full. A
    /// caller with little time, the keeper's hook, sets this false: it then reads nothing
    /// until the worker has made the first reading, and reports the pass as still reading.
    pub backfill: bool,
}

/// What [`Collector::run`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pass {
    /// How far reading has got; `None` when the lock was not got, so nothing was read.
    pub progress: Option<Progress>,
    /// The totals changed, by this pass or by another writer's.
    pub changed: bool,
}

/// What the collector knows of the file on disk.
#[derive(Debug, Default)]
pub(super) struct Disk {
    /// The stamp of the file as this writer last loaded or saved it.
    stamp: Option<Stamp>,
    /// Something is held that the file lacks, as a save failed.
    unsaved: bool,
    /// The last save was refused as too big: no more are tried until files vanish.
    too_big: bool,
    /// When this writer last saved.
    saved_ms: Option<u64>,
}

impl Collector {
    /// Sets the labels of the live sessions, by id. Each pass gives them, under the lock, to
    /// the sessions the history holds, as [`History::relabel`] does: a label that changes
    /// nothing saves nothing, and one that does is saved as a new total would be.
    pub fn want_labels(&mut self, labels: Labels) {
        self.wanted = labels;
    }

    /// Saves what a pass left unsaved because of `save_every_ms`, if the file is still as
    /// this writer left it; when another writer saved since, what is held is dropped and read
    /// again later. Called when the worker stops.
    pub fn flush(&mut self, settings: &Settings, now_ms: u64) -> io::Result<()> {
        let dir = tokens_file::dir(&settings.paths.state_dir);
        if !self.disk.unsaved {
            return Ok(());
        }
        let Some(held) = tokens_file::lock(&dir, settings.uid, settings.lock_wait_ms)? else {
            return Ok(());
        };
        if tokens_file::stamp(&dir) == self.disk.stamp {
            self.save(&held, &dir, now_ms)?;
        }
        Ok(())
    }

    /// Writes the history unless a save was refused as too big and nothing has gone since.
    fn save(&mut self, held: &tokens_file::Lock, dir: &Path, now_ms: u64) -> io::Result<()> {
        if self.disk.too_big {
            return Ok(());
        }
        match tokens_file::save(held, dir, self.history(), self.ledger()) {
            Ok(stamp) => {
                self.disk.stamp = Some(stamp);
                self.disk.unsaved = false;
                self.disk.saved_ms = Some(now_ms);
            }
            Err(e) if e.kind() == ErrorKind::FileTooLarge => self.disk.too_big = true,
            Err(e) => return Err(e),
        }
        Ok(())
    }

    /// One pass over the transcripts under `settings`, within `budget`. Nothing is created
    /// when there is no transcript and no history file. With the lock held: a history file
    /// saved by another writer since this one's last is adopted whole, the pass reads, old
    /// hours are folded once every changed file is read, and the history is saved if it
    /// changed. A save that fails keeps the totals in memory for the next pass.
    pub fn run(
        &mut self,
        settings: &Settings,
        budget: &Budget,
        now_ms: u64,
        offset_at: TryOffsetAt,
        clock: &dyn Fn() -> u64,
    ) -> io::Result<Pass> {
        let files = scan(&settings.paths.projects_dir());
        self.run_listed(&files, settings, budget, now_ms, offset_at, clock)
    }

    /// [`Collector::run`] over a listing of the transcripts the caller made already, so that
    /// a caller that needs the listing too does not walk the directories twice.
    pub fn run_listed(
        &mut self,
        files: &[FileMeta],
        settings: &Settings,
        budget: &Budget,
        now_ms: u64,
        offset_at: TryOffsetAt,
        clock: &dyn Fn() -> u64,
    ) -> io::Result<Pass> {
        let dir = tokens_file::dir(&settings.paths.state_dir);
        if files.is_empty()
            && tokens_file::stamp(&dir).is_none()
            && self.history().sessions.is_empty()
        {
            return Ok(Pass {
                progress: Some(Progress::NoData),
                changed: false,
            });
        }
        let Some(held) = tokens_file::lock(&dir, settings.uid, settings.lock_wait_ms)? else {
            return Ok(Pass {
                progress: None,
                changed: false,
            });
        };
        let mut changed = false;
        if tokens_file::stamp(&dir) != self.disk.stamp {
            // The old ledger goes before the new one comes: with both held, a reload of
            // 344,000 ids took 62 MB against 36. No file has this stamp, its inode being 0,
            // so if the load fails the next pass loads again before it reads a line.
            self.ledger = Ledger::default();
            self.disk.stamp = Some(Stamp::default());
            self.disk.unsaved = false;
            let (history, ledger) = match tokens_file::load(&held, &dir, now_ms)? {
                Loaded::Ok(history, ledger) => (history, ledger),
                Loaded::Missing | Loaded::SetAside(_) => (History::default(), Ledger::default()),
            };
            self.replace(history, ledger);
            self.disk.stamp = tokens_file::stamp(&dir);
            self.disk.too_big = false;
            changed = true;
        }
        if !settings.backfill && !self.history().backfill_done {
            return Ok(Pass {
                progress: Some(Progress::Reading {
                    done: 0,
                    found: files.len(),
                }),
                changed,
            });
        }
        let was_done = self.history().backfill_done;
        let mut cycle = self.cycle(files, budget, now_ms, clock);
        if cycle.reach != Reach::Partial
            && self
                .history
                .fold_within(now_ms / 1000, offset_at, FOLD_LOOKUPS)
        {
            cycle.totals_changed = true;
            cycle.dirty = true;
        }
        // After the reading, so that a session whose first reply this pass counted is named
        // in the same save.
        if self.history.relabel(&self.wanted) {
            cycle.totals_changed = true;
            cycle.dirty = true;
        }
        self.disk.unsaved |= cycle.dirty;
        if cycle.reach == Reach::Pruned {
            // Files vanished: the ledger is smaller, so a save may fit again.
            self.disk.too_big = false;
        }
        let spaced = self
            .disk
            .saved_ms
            .is_none_or(|at| now_ms.saturating_sub(at) >= settings.save_every_ms);
        if self.disk.unsaved && (spaced || !was_done && self.history().backfill_done) {
            self.save(&held, &dir, now_ms)?;
        }
        Ok(Pass {
            progress: Some(cycle.progress),
            changed: changed || cycle.totals_changed,
        })
    }
}
#[cfg(test)]
mod tests;
