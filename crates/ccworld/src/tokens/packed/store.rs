//! Where the settled cursors' ids are: in a block of memory, or in a [`Scratch`] outside it,
//! written a set at a time and read a stretch at a time. A write that fails brings the ids
//! back into memory. A read that fails leaves them unknown and marks the store broken for
//! good: nothing it answers from then on may be counted or saved.
//!
//! Must not know: what an id stands for, what a [`Scratch`] is made of.

use std::borrow::Cow;
use std::cell::Cell;
use std::fmt::Debug;
use std::io;

use super::{Settled, Span, slice, span};

/// Room outside the process's memory, of any size, that only its holder reads and writes.
pub trait Scratch: Debug + Send {
    /// Fills `buf` with the bytes at `at`, or says why it cannot.
    fn read_at(&self, buf: &mut [u8], at: u64) -> io::Result<()>;
    /// Writes all of `buf` at `at`, past the end too.
    fn write_at(&self, buf: &[u8], at: u64) -> io::Result<()>;
    /// New, empty room of the same kind.
    fn another(&self) -> io::Result<Box<dyn Scratch>>;
}

/// Ids in a scratch: the first `len` of it are the block the records' spans point into.
#[derive(Debug)]
pub(super) struct Filed {
    scratch: Box<dyn Scratch>,
    len: usize,
}

/// The most ids of several sets read at once: 32 KB, so that 345,000 ids lying in order cost
/// about 90 reads, through a buffer small enough to be used again.
const STRETCH: usize = 4096;

/// A stretch of the ids read from a scratch, so that sets that lie together cost one read.
#[derive(Default)]
pub(super) struct Window {
    at: usize,
    ids: Vec<u64>,
}

impl Settled {
    /// Moves the ids out of memory into `scratch`, each where it was. They stay in memory if
    /// it cannot be written; ids in a scratch already stay in theirs.
    pub fn file_ids(&mut self, scratch: Box<dyn Scratch>) {
        if self.filed.is_some() {
            return;
        }
        let ids = std::mem::take(&mut self.ids);
        self.filed = Some(Filed { scratch, len: 0 });
        self.append(&ids);
    }

    /// Whether the ids are outside memory.
    pub fn is_filed(&self) -> bool {
        self.filed.is_some()
    }

    /// A read of the scratch has failed: what is held may lack ids.
    pub fn broken(&self) -> bool {
        self.broken.get()
    }

    /// The ids of every record, a thawed one's as they were.
    pub fn set_ids(&self) -> usize {
        self.records.iter().map(|r| r.ids.len as usize).sum()
    }

    /// Gives `take` the ids of each record, thawed ones too, until it answers true; whether
    /// it did. Only what records point at is given, never what a moved set left behind.
    pub fn find_set(&self, mut take: impl FnMut(&[u64]) -> bool) -> bool {
        let mut window = Window::default();
        (0..self.records.len()).any(|i| match &self.filed {
            Some(filed) => {
                let spans = self.records[i..].iter().map(|r| r.ids);
                take(self.windowed(filed, spans, &mut window))
            }
            None => take(slice(&self.ids, self.records[i].ids)),
        })
    }

    /// How many ids the block holds, those no record points at too.
    pub(super) fn id_len(&self) -> usize {
        self.filed.as_ref().map_or(self.ids.len(), |f| f.len)
    }

    /// The ids at `span`, read by themselves.
    pub(super) fn ids_of(&self, span: Span) -> Cow<'_, [u64]> {
        match &self.filed {
            Some(f) => Cow::Owned(self.read(f, span.at as usize, span.len as usize)),
            None => Cow::Borrowed(slice(&self.ids, span)),
        }
    }

    /// The ids of the record at `i`, for a caller that goes through the records in order.
    pub(super) fn ids_through(&self, i: usize, window: &mut Window) -> Cow<'_, [u64]> {
        let mut spans = self.records.iter().skip(i).map(|r| r.ids);
        match &self.filed {
            Some(filed) => Cow::Owned(self.windowed(filed, spans, window).to_vec()),
            None => Cow::Borrowed(spans.next().map_or(&[], |s| slice(&self.ids, s))),
        }
    }

    /// Every id of the block, read from the scratch if it is there.
    fn all_ids(&self) -> Cow<'_, [u64]> {
        match &self.filed {
            Some(f) => Cow::Owned(self.read(f, 0, f.len)),
            None => Cow::Borrowed(&self.ids),
        }
    }

    fn read(&self, filed: &Filed, at: usize, len: usize) -> Vec<u64> {
        let mut bytes = vec![0; len * 8];
        if filed.scratch.read_at(&mut bytes, at as u64 * 8).is_err() {
            self.broken.set(true);
            return Vec::new();
        }
        let ids = bytes.as_chunks::<8>().0.iter();
        ids.map(|&id| u64::from_le_bytes(id)).collect()
    }

    /// The ids at the first of `spans`, from `window` if it has them all, else read into it
    /// with those of the spans after it that lie on from there: the ids a caller going through
    /// `spans` asks for next, and no others, however the sets have moved. Empty if they cannot
    /// be read.
    fn windowed<'w>(
        &self,
        filed: &Filed,
        mut spans: impl Iterator<Item = Span>,
        window: &'w mut Window,
    ) -> &'w [u64] {
        // An empty set is nothing to read, and must not put another stretch in the window.
        let Some(first) = spans.next().filter(|s| s.len > 0) else {
            return &[];
        };
        let (at, len) = (first.at as usize, first.len as usize);
        if at < window.at || at + len > window.at + window.ids.len() {
            let mut run = len;
            for next in spans.filter(|s| s.len > 0) {
                let (from, more) = (next.at as usize, next.len as usize);
                if from != at + run || run + more > STRETCH {
                    break;
                }
                run += more;
            }
            window.ids = self.read(filed, at, run);
            window.at = at;
        }
        let from = at - window.at;
        window.ids.get(from..from + len).unwrap_or_default()
    }

    /// Puts `ids` at the end of the block, in place of those at `old` if they were the last.
    pub(super) fn put_ids(&mut self, old: Option<Span>, ids: &[u64]) -> Span {
        if let Some(old) = old {
            if old.at as usize + old.len as usize == self.id_len() {
                self.truncate_ids(old.at as usize);
            } else {
                self.spare += old.len as usize;
            }
        }
        let at = self.id_len();
        self.append(ids);
        span(at, ids.len())
    }

    fn truncate_ids(&mut self, len: usize) {
        match &mut self.filed {
            Some(filed) => filed.len = len,
            None => self.ids.truncate(len),
        }
    }

    fn append(&mut self, ids: &[u64]) {
        if let Some(filed) = &mut self.filed {
            let bytes: Vec<u8> = ids.iter().flat_map(|id| id.to_le_bytes()).collect();
            let at = filed.len as u64 * 8;
            if filed.scratch.write_at(&bytes, at).is_ok() {
                filed.len += ids.len();
                return;
            }
            // Read while the scratch is still the store: what was written before stands.
            self.ids = self.all_ids().into_owned();
            self.filed = None;
        }
        self.ids.extend_from_slice(ids);
    }

    /// Forgets every record, and keeps the room.
    pub(super) fn clear(&mut self) {
        self.records.clear();
        self.text.clear();
        self.truncate_ids(0);
        self.spare = 0;
    }

    /// Moves the ids of the records down over what no record points at, in the order they lie.
    /// Ids in a scratch go to a new one, so that a write that fails leaves the old to be read.
    pub(super) fn close_up(&mut self) {
        let mut order: Vec<usize> = (0..self.records.len()).collect();
        order.sort_unstable_by_key(|&i| self.records[i].ids.at);
        self.spare = 0;
        if let Some(old) = self.filed.take() {
            // With no new room, the ids go to the empty block in memory.
            let room = old.scratch.another().ok();
            self.filed = room.map(|scratch| Filed { scratch, len: 0 });
            let mut window = Window::default();
            for (done, &i) in order.iter().enumerate() {
                let spans = order[done..].iter().map(|&j| self.records[j].ids);
                let ids = self.windowed(&old, spans, &mut window);
                let at = self.id_len();
                self.append(ids);
                self.records[i].ids = span(at, ids.len());
            }
            return;
        }
        let mut write = 0;
        for i in order {
            let from = self.records[i].ids;
            let (at, len) = (from.at as usize, from.len as usize);
            if at + len <= self.ids.len() {
                self.ids.copy_within(at..at + len, write);
            }
            self.records[i].ids = span(write, len);
            write += len;
        }
        self.ids.truncate(write);
    }
}

/// A copy with its ids in memory, so that no two ledgers write to one scratch.
impl Clone for Settled {
    fn clone(&self) -> Settled {
        let ids = self.all_ids().into_owned();
        Settled {
            records: self.records.clone(),
            text: self.text.clone(),
            ids,
            filed: None,
            spare: self.spare,
            // After the ids are read, which may have failed.
            broken: Cell::new(self.broken()),
            hint: Cell::new(self.hint.get()),
        }
    }
}

#[cfg(test)]
pub mod fake;
#[cfg(test)]
mod tests;
