//! The cursors of the files nobody is reading at the moment, in three large blocks: a record
//! of numbers for each file, every path and session name end to end, and every id end to end.
//! A cursor of its own, with a path, a session name and a block of ids, was thousands of small
//! blocks, and what was freed between them stayed in the process's footprint. A large block
//! freed does not give its pages back either (measured on macOS), so the three blocks keep
//! their room and are changed in place: a block that moves leaves its old pages behind. The
//! block of ids, by far the largest, may be outside memory instead (`store`).
//!
//! Must not know: what an id stands for, how the file is read, JSON.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::collections::btree_map;
use std::iter::Peekable;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use super::{Cursor, Starter, StreamState};

mod cursor_ref;
mod dirs;
mod gallop;
mod store;

pub use cursor_ref::CursorRef;
pub use store::Scratch;
#[cfg(test)]
pub use store::fake;
use store::{Filed, Window};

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

/// How many records back a folder is looked for when a path is added.
const FOLDERS_BACK: usize = 8;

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
    folder: Span,
    name: Span,
    session: Span,
    ids: Span,
    flags: u8,
    started: [Starter; 2],
}

/// The settled cursors, by path in the order a map of paths has.
///
/// Blocks that grow by doubling leave what they were behind, in the footprint: a ledger built
/// by adding to them would hold twice what it needs. [`Packer`] reserves room for the largest
/// file read instead, which costs address space only until it is written.
#[derive(Debug, Default)]
pub struct Settled {
    records: Vec<Record>,
    text: Vec<u8>,
    /// The block of ids, when it is in memory; empty while `filed` holds it.
    ids: Vec<u64>,
    filed: Option<Filed>,
    /// Ids in the block that no record points at.
    spare: usize,
    /// Set by a read of `filed` that failed.
    broken: Cell<bool>,
    /// Where the last search ended: a lookup of the file after it starts there.
    hint: Cell<usize>,
}

impl Settled {
    fn path_of(&self, r: &Record) -> Cow<'_, Path> {
        path_in(&self.text, r)
    }

    fn view<'a>(&'a self, r: &Record) -> CursorRef<'a> {
        self.view_with(r, self.ids_of(r.ids))
    }

    fn view_with<'a>(&'a self, r: &Record, ids: Cow<'a, [u64]>) -> CursorRef<'a> {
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
            ids,
            last_counted: has(LAST).then_some(r.last),
        }
    }

    fn find(&self, file: &Path) -> Result<usize, usize> {
        let probe = dirs::Probe::new(file);
        let found = gallop::search(&self.records, self.hint.get(), |r| {
            let (folder, name) = (slice(&self.text, r.folder), slice(&self.text, r.name));
            dirs::compare(folder, name, &probe)
        });
        let (Ok(at) | Err(at)) = found;
        self.hint.set(at);
        found
    }

    /// The paths of the records, thawed ones too.
    pub fn paths(&self) -> impl Iterator<Item = Cow<'_, Path>> {
        self.records.iter().map(|r| self.path_of(r))
    }

    /// The ids of every record, each in ascending order; a thawed record's are what it held
    /// when it was thawed. Only for ids held in memory.
    #[cfg(test)]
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
    pub fn last_path(&self) -> Option<Cow<'_, Path>> {
        self.records.last().map(|r| self.path_of(r))
    }

    /// Every cursor, by file.
    pub fn to_map(&self) -> BTreeMap<PathBuf, Cursor> {
        let each = |r| (self.path_of(r).into_owned(), self.view(r).to_cursor());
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
        if self.spare > self.id_len() / 4 {
            self.close_up();
        }
    }

    /// Drops every record whose path `keep` refuses; whether any went. Cursors thawed are the
    /// caller's to drop.
    pub fn retain(&mut self, keep: impl Fn(&Path) -> bool) -> bool {
        let before = self.records.len();
        let text = &self.text;
        self.records.retain(|r| keep(&path_in(text, r)));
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
            _ => self.put_ids(old.map(|o| o.ids), &c.ids),
        };
        let (folder, name) = if let Some(o) = old {
            (o.folder, o.name)
        } else {
            let (folder, name) = dirs::split(path.as_os_str().as_bytes());
            (self.put_folder(folder), self.put_text(name, None))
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
            folder,
            name,
            session,
            ids,
            flags: flag(c.stream.first_seen_main, MAIN)
                | flag(c.stream.first_seen_sidechain, SIDE)
                | flag(c.last_counted.is_some(), LAST),
            started: c.started,
        }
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

    /// Puts a folder at the end of the text, unless one of the last few records says it too:
    /// the files of a folder lie together, with a session's subagents' folder between.
    fn put_folder(&mut self, folder: &[u8]) -> Span {
        let said = self.records.iter().rev().take(FOLDERS_BACK);
        let said = said
            .map(|r| r.folder)
            .find(|f| slice(&self.text, *f) == folder);
        said.unwrap_or_else(|| self.put_text(folder, None))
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
        let mut places = Vec::with_capacity(self.records.len() * 3);
        for (i, r) in self.records.iter().enumerate() {
            places.push((r.folder.at, r.folder.len, i, 0_u8));
            places.push((r.name.at, r.name.len, i, 1));
            places.push((r.session.at, r.session.len, i, 2));
        }
        places.sort_unstable();
        let mut write = 0;
        let mut last: Option<((u32, u32), Span)> = None;
        for (at, len, i, part) in places {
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
            match part {
                0 => self.records[i].folder = now,
                1 => self.records[i].name = now,
                _ => self.records[i].session = now,
            }
        }
        self.text.truncate(write);
    }
}

/// The cursors of a ledger, settled and not, in the order of their paths.
pub struct Entries<'a> {
    settled: &'a Settled,
    next: usize,
    live: Peekable<btree_map::Iter<'a, PathBuf, Cursor>>,
    window: Window,
}

impl<'a> Entries<'a> {
    /// The cursors of `settled` that are not thawed, and `live`.
    pub fn new(settled: &'a Settled, live: &'a BTreeMap<PathBuf, Cursor>) -> Entries<'a> {
        Entries {
            settled,
            next: 0,
            live: live.iter().peekable(),
            window: Window::default(),
        }
    }
}

impl<'a> Iterator for Entries<'a> {
    type Item = (Cow<'a, Path>, CursorRef<'a>);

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
            (Some(r), Some((path, _))) => *settled.path_of(r) < *path.as_path(),
        };
        if held_first {
            let r = head?;
            let ids = settled.ids_through(self.next, &mut self.window);
            self.next += 1;
            return Some((settled.path_of(r), settled.view_with(r, ids)));
        }
        let (path, cursor) = self.live.next()?;
        Some((Cow::Borrowed(path.as_path()), CursorRef::from(cursor)))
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
                && self
                    .settled
                    .last_path()
                    .is_none_or(|l| *l < *path.as_path())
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
                ..Settled::default()
            },
            unordered: None,
        }
    }

    /// A packer whose ids go to `scratch` as they come, so that memory never holds them all.
    pub fn filed(scratch: Box<dyn Scratch>) -> Packer {
        let mut packer = Packer::with_room(0, ROOM_TEXT, ROOM_RECORDS);
        packer.settled.file_ids(scratch);
        packer
    }

    /// What was collected, held as the ledger holds settled cursors.
    pub fn finish(self) -> Settled {
        let mut settled = self.settled;
        if let Some(all) = self.unordered {
            // In place: the room is reserved already, and a scratch is written from its start.
            settled.clear();
            for (path, cursor) in &all {
                settled.push(path, cursor);
            }
        }
        settled
    }
}

/// The path of the record `r`, whose folder and name are in `text`.
fn path_in<'a>(text: &'a [u8], r: &Record) -> Cow<'a, Path> {
    dirs::join(slice(text, r.folder), slice(text, r.name))
}

#[cfg(test)]
mod tests;
