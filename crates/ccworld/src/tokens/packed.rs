//! The cursors of the files nobody is reading at the moment, in three large blocks: a record
//! of numbers for each file, every path and session name end to end, and every id end to end.
//! A cursor of its own, with a path, a session name and a block of ids, was thousands of small
//! blocks, and what was freed between them stayed in the process's footprint. A large block
//! freed does not give its pages back either (measured on macOS), so the three blocks keep
//! their room and are changed in place: a block that moves leaves its old pages behind.
//!
//! Must not know: what an id stands for, how the file is read, JSON.

use std::collections::BTreeMap;
use std::collections::btree_map;
use std::ffi::OsStr;
use std::iter::Peekable;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use super::{Cursor, IdSet, Position, Starter, StreamState};

/// Where a run of bytes or ids sits in a block. A block past four billion is not held: such a
/// span reads as empty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Span {
    at: u32,
    len: u32,
}

fn span(at: usize, len: usize) -> Span {
    Span {
        at: u32::try_from(at).unwrap_or(u32::MAX),
        len: u32::try_from(len).unwrap_or(u32::MAX),
    }
}

fn slice<T>(block: &[T], span: Span) -> &[T] {
    let at = span.at as usize;
    block.get(at..at + span.len as usize).unwrap_or_default()
}

const MAIN: u8 = 1;
const SIDE: u8 = 2;
const LAST: u8 = 4;
/// The cursor is in the ledger's other map now, and this record is out of date until it comes
/// back.
const THAWED: u8 = 8;

/// One file's cursor, but for its path, session name and ids.
#[derive(Clone, Copy, Debug)]
struct Record {
    ino: u64,
    len: u64,
    mtime_ms: u64,
    offset: u64,
    last: u64,
    path: Span,
    session: Span,
    ids: Span,
    flags: u8,
    started: [Starter; 2],
}

/// A cursor read where it is held, without copying its ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorRef<'a> {
    /// [`Position::ino`].
    pub ino: u64,
    /// [`Position::len`].
    pub len: u64,
    /// [`Position::mtime_ms`].
    pub mtime_ms: u64,
    /// [`Position::offset`].
    pub offset: u64,
    /// [`Position::stream`].
    pub stream: StreamState,
    /// [`Position::started`].
    pub started: [Starter; 2],
    /// [`Position::session`].
    pub session: &'a str,
    /// [`Cursor::ids`], in ascending order.
    pub ids: &'a [u64],
    /// [`Cursor::last_counted`].
    pub last_counted: Option<u64>,
}

impl<'a> From<&'a Cursor> for CursorRef<'a> {
    fn from(c: &'a Cursor) -> CursorRef<'a> {
        let at = &c.at;
        CursorRef {
            ino: at.ino,
            len: at.len,
            mtime_ms: at.mtime_ms,
            offset: at.offset,
            stream: at.stream,
            started: at.started,
            session: &at.session,
            ids: &c.ids,
            last_counted: c.last_counted,
        }
    }
}

impl CursorRef<'_> {
    /// The cursor, with a block of its own for its ids.
    pub fn to_cursor(&self) -> Cursor {
        Cursor {
            at: Position {
                ino: self.ino,
                len: self.len,
                mtime_ms: self.mtime_ms,
                offset: self.offset,
                stream: self.stream,
                started: self.started,
                session: self.session.to_string(),
            },
            ids: self.ids.iter().copied().collect::<IdSet>(),
            last_counted: self.last_counted,
        }
    }
}

/// The settled cursors, by path in the order a map of paths has.
///
/// Blocks that grow by doubling leave what they were behind, in the footprint: a ledger built
/// by adding to them would hold twice what it needs. [`Packer`] reserves room for the largest
/// file read instead, which costs address space only until it is written.
#[derive(Clone, Debug, Default)]
pub struct Settled {
    records: Vec<Record>,
    text: Vec<u8>,
    ids: Vec<u64>,
    /// Ids in [`Settled::ids`] that no record points at.
    spare: usize,
}

impl Settled {
    fn path_of(&self, r: &Record) -> &Path {
        Path::new(OsStr::from_bytes(slice(&self.text, r.path)))
    }

    fn view<'a>(&'a self, r: &Record) -> CursorRef<'a> {
        let has = |flag| r.flags & flag != 0;
        CursorRef {
            ino: r.ino,
            len: r.len,
            mtime_ms: r.mtime_ms,
            offset: r.offset,
            stream: StreamState {
                first_seen_main: has(MAIN),
                first_seen_sidechain: has(SIDE),
            },
            started: r.started,
            session: str::from_utf8(slice(&self.text, r.session)).unwrap_or_default(),
            ids: slice(&self.ids, r.ids),
            last_counted: has(LAST).then_some(r.last),
        }
    }

    fn find(&self, file: &Path) -> Result<usize, usize> {
        self.records.binary_search_by(|r| self.path_of(r).cmp(file))
    }

    /// The paths of the records, thawed ones too.
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.records.iter().map(|r| self.path_of(r))
    }

    /// The ids of every record, each in ascending order; a thawed record's are what it held
    /// when it was thawed.
    pub fn sets(&self) -> impl Iterator<Item = &[u64]> + Clone {
        self.records.iter().map(|r| slice(&self.ids, r.ids))
    }

    /// When the file was last read, if it is held and not thawed: inode, length, mtime.
    pub fn stamp(&self, file: &Path) -> Option<[u64; 3]> {
        let r = self.records.get(self.find(file).ok()?)?;
        (r.flags & THAWED == 0).then_some([r.ino, r.len, r.mtime_ms])
    }

    /// The cursor of `file`, if it is settled, which then counts as thawed until [`Settled::fold`].
    pub fn take(&mut self, file: &Path) -> Option<Cursor> {
        let i = self.find(file).ok()?;
        let r = self.records.get(i)?;
        if r.flags & THAWED != 0 {
            return None;
        }
        let cursor = self.view(r).to_cursor();
        self.records.get_mut(i)?.flags |= THAWED;
        Some(cursor)
    }

    /// Adds the cursor of a path after every one held.
    pub fn push(&mut self, path: &Path, cursor: &Cursor) {
        let record = self.record(path, cursor, None);
        self.records.push(record);
    }

    /// The last path held, if any.
    pub fn last_path(&self) -> Option<&Path> {
        self.records.last().map(|r| self.path_of(r))
    }

    /// Every cursor, by file.
    pub fn to_map(&self) -> BTreeMap<PathBuf, Cursor> {
        let each = |r| (self.path_of(r).to_path_buf(), self.view(r).to_cursor());
        self.records.iter().map(each).collect()
    }

    /// Takes the cursors of `live` in, whether they were thawed from here or are of new files,
    /// and leaves it empty.
    pub fn fold(&mut self, live: &mut BTreeMap<PathBuf, Cursor>) {
        let mut fresh = Vec::new();
        for (path, cursor) in std::mem::take(live) {
            match self.find(&path) {
                Ok(i) => {
                    let old = self.records[i];
                    self.records[i] = self.record(&path, &cursor, Some(old));
                }
                Err(at) => fresh.push((at, self.record(&path, &cursor, None))),
            }
        }
        // Placed in the room the block has, the held records moved up from the back.
        if !fresh.is_empty() {
            let mut tail = self.records.len();
            self.records.extend(fresh.iter().map(|f| f.1));
            let mut end = self.records.len();
            for (at, record) in fresh.into_iter().rev() {
                self.records.copy_within(at..tail, end - (tail - at));
                end -= tail - at;
                end -= 1;
                self.records[end] = record;
                tail = at;
            }
        }
        // Ids moved to the end leave their old place behind; the places are closed up once
        // they are a quarter, which moves the ids within their block.
        if self.spare > self.ids.len() / 4 {
            self.close_up();
        }
    }

    /// Drops every record whose path `keep` refuses; whether any went. Cursors thawed are the
    /// caller's to drop.
    pub fn retain(&mut self, keep: impl Fn(&Path) -> bool) -> bool {
        let before = self.records.len();
        let text = &self.text;
        self.records
            .retain(|r| keep(Path::new(OsStr::from_bytes(slice(text, r.path)))));
        if self.records.len() == before {
            return false;
        }
        self.close_up();
        self.close_up_text();
        true
    }

    /// A record of `cursor`, with its path, session name and ids put where they belong:
    /// where `old`, the record of the same file, had them if they are as they were.
    fn record(&mut self, path: &Path, cursor: &Cursor, old: Option<Record>) -> Record {
        let c = CursorRef::from(cursor);
        let ids = match old {
            Some(o) if o.ids.len as usize == c.ids.len() => o.ids,
            _ => self.put_ids(old.map(|o| o.ids), c.ids),
        };
        let path = match old {
            Some(o) => o.path,
            None => self.put_text(path.as_os_str().as_bytes(), None),
        };
        let session = match old {
            Some(o) if slice(&self.text, o.session) == c.session.as_bytes() => o.session,
            _ => {
                let near = self.records.last().map(|r| r.session);
                self.put_text(c.session.as_bytes(), near)
            }
        };
        let flag = |on, bit| if on { bit } else { 0 };
        Record {
            ino: c.ino,
            len: c.len,
            mtime_ms: c.mtime_ms,
            offset: c.offset,
            last: c.last_counted.unwrap_or_default(),
            path,
            session,
            ids,
            flags: flag(c.stream.first_seen_main, MAIN)
                | flag(c.stream.first_seen_sidechain, SIDE)
                | flag(c.last_counted.is_some(), LAST),
            started: c.started,
        }
    }

    /// Puts `ids` at the end of the block, in place of those at `old` if they were the last.
    fn put_ids(&mut self, old: Option<Span>, ids: &[u64]) -> Span {
        if let Some(old) = old {
            if old.at as usize + old.len as usize == self.ids.len() {
                self.ids.truncate(old.at as usize);
            } else {
                self.spare += old.len as usize;
            }
        }
        let at = self.ids.len();
        self.ids.extend_from_slice(ids);
        span(at, ids.len())
    }

    /// Puts `bytes` at the end of the text, unless `near` already says them.
    fn put_text(&mut self, bytes: &[u8], near: Option<Span>) -> Span {
        if let Some(near) = near.filter(|n| slice(&self.text, *n) == bytes) {
            return near;
        }
        let at = self.text.len();
        self.text.extend_from_slice(bytes);
        span(at, bytes.len())
    }

    /// Moves the paths and names of the records down over what no record points at. A name
    /// the record before says too is held once.
    fn close_up_text(&mut self) {
        let mut prev: Option<Span> = None;
        for r in &mut self.records {
            match prev {
                Some(p) if slice(&self.text, p) == slice(&self.text, r.session) => r.session = p,
                _ => {}
            }
            prev = Some(r.session);
        }
        // Where each is, and whose; one place is moved once however many say it.
        let mut places = Vec::with_capacity(self.records.len() * 2);
        for (i, r) in self.records.iter().enumerate() {
            places.push((r.path.at, r.path.len, i, false));
            places.push((r.session.at, r.session.len, i, true));
        }
        places.sort_unstable();
        let mut write = 0;
        let mut last: Option<((u32, u32), Span)> = None;
        for (at, len, i, is_session) in places {
            let now = match last {
                Some((key, now)) if key == (at, len) => now,
                _ => {
                    let (from, n) = (at as usize, len as usize);
                    if from + n <= self.text.len() {
                        self.text.copy_within(from..from + n, write);
                    }
                    write += n;
                    span(write - n, n)
                }
            };
            last = Some(((at, len), now));
            if is_session {
                self.records[i].session = now;
            } else {
                self.records[i].path = now;
            }
        }
        self.text.truncate(write);
    }

    /// Moves the ids of the records down over what no record points at, in the order they lie.
    fn close_up(&mut self) {
        let mut order: Vec<usize> = (0..self.records.len()).collect();
        order.sort_unstable_by_key(|&i| self.records[i].ids.at);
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
        self.spare = 0;
    }
}

/// The cursors of a ledger, settled and not, in the order of their paths.
pub struct Entries<'a> {
    settled: &'a Settled,
    next: usize,
    live: Peekable<btree_map::Iter<'a, PathBuf, Cursor>>,
}

impl<'a> Entries<'a> {
    /// The cursors of `settled` that are not thawed, and `live`.
    pub fn new(settled: &'a Settled, live: &'a BTreeMap<PathBuf, Cursor>) -> Entries<'a> {
        Entries {
            settled,
            next: 0,
            live: live.iter().peekable(),
        }
    }
}

impl<'a> Iterator for Entries<'a> {
    type Item = (&'a Path, CursorRef<'a>);

    fn next(&mut self) -> Option<Self::Item> {
        let settled = self.settled;
        let mut head = settled.records.get(self.next);
        while head.is_some_and(|r| r.flags & THAWED != 0) {
            self.next += 1;
            head = settled.records.get(self.next);
        }
        let held_first = match (head, self.live.peek()) {
            (None, None) => return None,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (Some(r), Some((path, _))) => settled.path_of(r) < path.as_path(),
        };
        if held_first {
            let r = head?;
            self.next += 1;
            return Some((settled.path_of(r), settled.view(r)));
        }
        let (path, cursor) = self.live.next()?;
        Some((path.as_path(), CursorRef::from(cursor)))
    }
}

/// Collects the cursors a file gives, one by one, into a [`Settled`]. They come in the order
/// of their paths when this program wrote the file, and a file edited by hand may give them in
/// any order, and one twice: the last of a path is kept, as a map keeps it.
pub struct Packer {
    settled: Settled,
    /// Every cursor so far, once one has come out of order.
    unordered: Option<BTreeMap<PathBuf, Cursor>>,
}

/// Room reserved for what the largest file read, of 64 MB, can hold: its ids take 19 bytes
/// each, a path and its numbers at least 100. Room not used is never touched, so it costs
/// no memory, while giving it back would move the blocks, and what a move leaves stays in the
/// process's footprint.
const ROOM_IDS: usize = 4 << 20;
const ROOM_TEXT: usize = 16 << 20;
const ROOM_RECORDS: usize = 1 << 19;

impl Default for Packer {
    fn default() -> Packer {
        Packer::with_room(ROOM_IDS, ROOM_TEXT, ROOM_RECORDS)
    }
}

impl Extend<(PathBuf, Cursor)> for Packer {
    fn extend<I: IntoIterator<Item = (PathBuf, Cursor)>>(&mut self, entries: I) {
        for (path, cursor) in entries {
            if self.unordered.is_none()
                && self.settled.last_path().is_none_or(|l| l < path.as_path())
            {
                self.settled.push(&path, &cursor);
                continue;
            }
            let all = self.unordered.get_or_insert_with(|| self.settled.to_map());
            all.insert(path, cursor);
        }
    }
}

impl Packer {
    /// A packer with room for that many ids, bytes of paths and session names, and files.
    pub fn with_room(ids: usize, text: usize, records: usize) -> Packer {
        Packer {
            settled: Settled {
                records: Vec::with_capacity(records),
                text: Vec::with_capacity(text),
                ids: Vec::with_capacity(ids),
                spare: 0,
            },
            unordered: None,
        }
    }

    /// What was collected, held as the ledger holds settled cursors.
    pub fn finish(self) -> Settled {
        let mut settled = self.settled;
        if let Some(all) = self.unordered {
            settled = Packer::default().settled;
            for (path, cursor) in &all {
                settled.push(path, cursor);
            }
        }
        settled
    }
}

#[cfg(test)]
mod tests;
