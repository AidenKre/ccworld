//! The ledger: which replies have been counted, held as a cursor per transcript file. Most
//! cursors are settled in [`Settled`]'s few large blocks; the few a pass reads or writes are
//! cursors of their own until the ledger rests. The settled ones' ids may be outside memory;
//! if they cannot be read back the ledger is broken, and nothing it says may be counted.
//!
//! Must not know: how transcripts are read or saved.

use std::borrow::Cow;
use std::collections::BTreeMap;
#[cfg(test)]
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::ids::{Sets, Union};
use super::packed::{Entries, Packer, Scratch, Settled};
use super::{Cursor, Position, Reply, id_hash};

/// What makes counting exactly-once: a cursor per transcript file. A reply is counted the
/// first time any file shows it, and stays known while any file that showed it is listed.
///
/// A file's cursor is in one of two places. Most are settled, in a few large blocks. A file
/// that is read or written moves to `live`, a map of cursors of their own, until the ledger
/// rests or too many are there, when they go back.
#[derive(Clone, Debug, Default)]
pub struct Ledger {
    settled: Settled,
    live: BTreeMap<PathBuf, Cursor>,
    /// Answers for the ids of every cursor together, so a lookup need not visit each. Every id
    /// put in a cursor goes through [`Ledger::note`], or the union would deny it.
    pub(super) union: Box<Union>,
}

/// The most cursors of their own, before they go back among the settled ones.
const LIVE_MOST: usize = 512;

impl PartialEq for Ledger {
    fn eq(&self, other: &Ledger) -> bool {
        self.entries().eq(other.entries())
    }
}

impl Eq for Ledger {}

impl Ledger {
    /// A ledger of `cursors` held in a map: what the tests make. A load gives its cursors to a
    /// [`Packer`] and does not build the map.
    pub fn from_cursors(cursors: BTreeMap<PathBuf, Cursor>) -> Ledger {
        let ids: usize = cursors.values().map(|c| c.ids.len()).sum();
        let text = cursors
            .iter()
            .map(|(p, c)| p.as_os_str().len() + c.at.session.len());
        let text: usize = text.sum();
        // A quarter over, for what is added later: room not used costs nothing.
        let mut packer = Packer::with_room(ids + ids / 4, text + text / 4, cursors.len() * 5 / 4);
        packer.extend(cursors);
        Ledger::settled(packer.finish())
    }

    /// A ledger of the cursors `settled` holds.
    pub fn settled(settled: Settled) -> Ledger {
        let live = BTreeMap::new();
        let union = Box::new(Union::of(&all(&settled, &live)));
        Ledger {
            settled,
            live,
            union,
        }
    }

    /// Moves the settled cursors' ids out of memory into `scratch`, where they stay until it
    /// cannot be written.
    pub fn file_ids(&mut self, scratch: Box<dyn Scratch>) {
        self.settled.file_ids(scratch);
    }

    /// Ids could not be read back: nothing counted since is to be trusted, and the ledger is
    /// to be loaded again.
    pub fn broken(&self) -> bool {
        self.settled.broken()
    }

    /// Whether the settled ids are outside memory.
    #[cfg(test)]
    pub fn is_filed(&self) -> bool {
        self.settled.is_filed()
    }

    /// Every cursor, by file, in the order of their paths.
    pub fn entries(&self) -> Entries<'_> {
        Entries::new(&self.settled, &self.live)
    }

    /// Every cursor, by file.
    #[cfg(test)]
    pub fn cursors(&self) -> BTreeMap<PathBuf, Cursor> {
        let each = |(path, cursor): (Cow<'_, Path>, super::CursorRef<'_>)| {
            (path.into_owned(), cursor.to_cursor())
        };
        self.entries().map(each).collect()
    }

    /// Every path a cursor is held for, some of them twice.
    pub fn paths(&self) -> impl Iterator<Item = Cow<'_, Path>> {
        let live = self.live.keys().map(|p| Cow::Borrowed(p.as_path()));
        self.settled.paths().chain(live)
    }

    /// Inode, length and modification time of `file` when last read, if it has a cursor.
    pub fn stamp(&self, file: &Path) -> Option<[u64; 3]> {
        let live = self
            .live
            .get(file)
            .map(|c| [c.at.ino, c.at.len, c.at.mtime_ms]);
        live.or_else(|| self.settled.stamp(file))
    }

    /// Where reading `file` has got to; a file not seen before starts at the default.
    pub fn position(&mut self, file: &Path) -> &mut Position {
        &mut thaw(&mut self.settled, &mut self.live, file).at
    }

    /// Some file listed has shown the reply.
    pub fn seen(&self, id_hash: u64) -> bool {
        self.union.holds(id_hash, &all(&self.settled, &self.live))
    }

    /// Whether `reply`, just read from `file`, is to be counted. It is noted as held by
    /// `file` either way. A reply is new only if no file has shown it; a top-up counts only
    /// if the reply read from `file` just before it did.
    pub fn admit(&mut self, file: &Path, reply: &Reply) -> bool {
        let id = id_hash(&reply.id);
        if reply.top_up {
            return thaw(&mut self.settled, &mut self.live, file).last_counted == Some(id);
        }
        self.note(file, id, true)
    }

    /// Whether the compaction known by `key`, just read from `file`, is to be counted: only if
    /// no file has shown it. It is noted as held by `file` either way, as a reply is, and
    /// leaves the reply a top-up may follow as it was.
    pub fn admit_compaction(&mut self, file: &Path, key: &str) -> bool {
        self.admit_key(file, key)
    }

    /// Whether the mark known by `key` (a tool call or result), just read from `file`, is to
    /// be counted, as [`Ledger::admit_compaction`] decides for a compaction.
    pub fn admit_key(&mut self, file: &Path, key: &str) -> bool {
        self.note(file, id_hash(key), false)
    }

    /// [`Ledger::forget_missing_where`] for a set of paths held.
    #[cfg(test)]
    pub fn forget_missing(&mut self, present: &BTreeSet<PathBuf>) -> bool {
        self.forget_missing_where(|file| present.contains(file))
    }

    /// Drops the cursor, and so the ids, of every file `present` refuses; whether any went.
    /// `present` must be true of every transcript that exists: a file left out of a failed or
    /// partial scan loses its ids, and its replies are counted again when it is next read.
    pub fn forget_missing_where(&mut self, present: impl Fn(&Path) -> bool) -> bool {
        let before = self.live.len();
        self.live.retain(|file, _| present(file));
        let gone = self.settled.retain(&present);
        if gone || self.live.len() != before {
            // Built again rather than counted down: files go rarely, and a filter cannot
            // give an id back.
            *self.union = Union::of(&all(&self.settled, &self.live));
        }
        gone || self.live.len() != before
    }

    /// Ends a pass that left files to read: what looking ids up copied of those outside
    /// memory is dropped, since held it is what filing them is there to save. Copies of ids
    /// in memory stay for the next pass.
    pub fn pause(&mut self) {
        if self.settled.is_filed() {
            self.union.rest();
        }
    }

    /// Gives back what a long stretch of reading held to look ids up faster, and settles the
    /// cursors of the files read.
    pub fn rest(&mut self) {
        self.union.rest();
        self.settled.fold(&mut self.live);
    }

    /// Puts `id` in `file`'s cursor; whether no file had shown it. Of a `reply`, which a
    /// top-up may follow, the cursor keeps whether it was counted.
    fn note(&mut self, file: &Path, id: u64, reply: bool) -> bool {
        // One walk to the cursor where no search is needed: comparing paths costs more than
        // everything else here.
        let mut cursor = thaw(&mut self.settled, &mut self.live, file);
        // The file itself is asked first: a transcript repeats an id on the lines after it.
        let held = cursor.ids.holds(id)
            || if let Some(held) = self.union.sure(id) {
                held
            } else {
                let found = self.union.find(id, &all(&self.settled, &self.live));
                cursor = thaw(&mut self.settled, &mut self.live, file);
                found
            };
        // An id that could not be read back may be one counted before.
        let held = held || self.settled.broken();
        cursor.ids.insert(id);
        if reply {
            cursor.last_counted = (!held).then_some(id);
        }
        if !held {
            self.union.add(id, &all(&self.settled, &self.live));
        }
        !held
    }
}

/// The cursor of `file` among `live`, taken from `settled` if it is there.
fn thaw<'a>(
    settled: &mut Settled,
    live: &'a mut BTreeMap<PathBuf, Cursor>,
    file: &Path,
) -> &'a mut Cursor {
    if live.len() >= LIVE_MOST && !live.contains_key(file) {
        settled.fold(live);
    }
    live.entry(file.to_path_buf())
        .or_insert_with(|| settled.take(file).unwrap_or_default())
}

/// The sets of every cursor, settled and live.
struct All<'a> {
    settled: &'a Settled,
    live: &'a BTreeMap<PathBuf, Cursor>,
}

fn all<'a>(settled: &'a Settled, live: &'a BTreeMap<PathBuf, Cursor>) -> All<'a> {
    All { settled, live }
}

impl Sets for All<'_> {
    fn total(&self) -> usize {
        let live: usize = self.live.values().map(|c| c.ids.len()).sum();
        self.settled.set_ids() + live
    }

    fn find_set(&self, take: &mut dyn FnMut(&[u64]) -> bool) -> bool {
        self.settled.find_set(&mut *take) || self.live.values().any(|c| take(&c.ids))
    }

    fn costly(&self) -> bool {
        self.settled.is_filed()
    }
}

#[cfg(test)]
mod filed_tests;
#[cfg(test)]
mod tests;
