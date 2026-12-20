//! A remembered view of the transcript folders, looked at again only where something can have
//! changed. A folder's modification time changes when a file in it is made, removed or
//! renamed, but not when one grows; so a file written lately is looked at every time, and
//! the rest of a folder a part at a time ([`Share`]), so that no look has to stat thousands
//! of files at once.
//!
//! Must not know: what the files hold, which session they belong to, who asks.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, Metadata};
use std::io;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

mod share;

pub use share::{ROUNDS, SWEEP_MS, Share, WARM_PER_LOOK};
use share::{Slots, turn};

/// A file not written for this long is looked at only with its share of a sweep.
pub const WARM_MS: u64 = 15 * 60_000;

/// A folder changed this lately may change again within its clock's granularity, so it is read
/// again at the next look.
const SETTLE_MS: u64 = 2_000;

/// Which names of each level of the tree are followed. Level 0 is the root.
#[derive(Clone, Copy)]
pub struct Rules {
    /// Whether a file called `name` in a folder of `level` is wanted.
    pub file: fn(level: u8, name: &str) -> bool,
    /// Whether the folder called `name` in a folder of `level` is entered.
    pub dir: fn(level: u8, name: &str) -> bool,
    /// Whether a link to a folder, called `name` in a folder of `level`, is entered as one.
    pub link: fn(level: u8, name: &str) -> bool,
    /// The one folder a folder of `level` enters, when it wants no file of its own. Such a
    /// folder, once read with that folder below it, is not looked at again: the folder below is,
    /// and tells all that the one above could, since only it is followed.
    pub sole: fn(level: u8) -> Option<&'static str>,
}

/// A file the last look went over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// Where it is.
    pub path: PathBuf,
    /// Its modification time, in milliseconds since the epoch.
    pub at_ms: u64,
    /// Its length in bytes.
    pub len: u64,
    /// When it was made, or its modification time where the file system does not say.
    pub born_ms: u64,
}

/// A file the last look went over, as the look hands it on: the folder and name are borrowed
/// from the look's own buffers and live only for the call that gets it.
#[derive(Clone, Copy, Debug)]
pub struct SeenRef<'a> {
    /// The folder it is in.
    pub dir: &'a Path,
    /// Its name in that folder, which holds no `/`.
    pub name: &'a str,
    /// Its modification time, in milliseconds since the epoch.
    pub at_ms: u64,
    /// Its length in bytes.
    pub len: u64,
    /// When it was made, or its modification time where the file system does not say.
    pub born_ms: u64,
}

/// One folder as last read. Packed, because a tree holds thousands: a folder with nothing
/// below it and nothing written lately owns two small strings and no other allocation, and
/// the path comes from the parent at each look and is not kept.
struct Folder {
    /// Its modification time when read; `None` before the first read.
    mtime: Option<SystemTime>,
    /// Read long enough after its last change to be trusted.
    settled: bool,
    /// The names of its wanted files, joined by `/`, which no name holds.
    names: Box<str>,
    /// How many names there are.
    count: usize,
    /// The files written within [`WARM_MS`] when last looked at, in order.
    warm: Box<[Box<str>]>,
    /// The folders below, in order of their names.
    subs: Box<[(Box<str>, Folder)]>,
}

/// What one look needs besides the folders.
struct Look<'a> {
    now_ms: u64,
    full: bool,
    round: usize,
    /// The number of this look.
    looks: usize,
    slots: Slots,
    share: Share<'a>,
    /// The folder being looked at is owned, or lies in one that is.
    owned: bool,
    rules: Rules,
    /// Whether a file written at this time is passed on.
    want: &'a dyn Fn(u64) -> bool,
    out: &'a mut dyn FnMut(SeenRef<'_>),
    stats: u64,
    removed: bool,
}

impl Look<'_> {
    /// Whether the file called `name` of a folder of `level`, not written lately, is to be
    /// looked at all the same.
    fn due(&self, level: u8, name: &str) -> bool {
        match self.share {
            Share::Rounds => turn(name) == self.round,
            Share::Hourly { owns } if self.owned || owns(level, name) => turn(name) == self.round,
            Share::Hourly { .. } => self.slots.holds(name),
            Share::Warm => false,
        }
    }

    /// Whether the warm file at `index` of `warm`, in order of their names, is left for a
    /// later look.
    fn rests(&self, index: usize, warm: usize) -> bool {
        !self.full && self.share.rests(index, warm, self.looks)
    }

    /// Looks at the folder `sub`, called `name` in a folder of `level`, at `path`.
    fn enter(&mut self, sub: &mut Folder, path: &mut PathBuf, level: u8, name: &str) {
        let was = self.owned;
        if let Share::Hourly { owns } = self.share {
            self.owned |= owns(level, name);
        }
        let kept = path.as_os_str().len();
        path.push(name);
        sub.look(path, level + 1, self);
        cut(path, kept);
        self.owned = was;
    }
}

/// The folders under one root, remembered between looks.
pub struct Tree {
    path: PathBuf,
    root: Folder,
    rules: Rules,
    round: usize,
    /// How many looks were made.
    looks: usize,
    /// When it was last looked at.
    looked_ms: Option<u64>,
    stats: u64,
}

/// `t` in milliseconds since the epoch.
fn ms(t: SystemTime) -> Option<u64> {
    u64::try_from(t.duration_since(UNIX_EPOCH).ok()?.as_millis()).ok()
}

/// `meta`'s modification time and creation time in milliseconds since the epoch.
fn times(meta: &Metadata) -> Option<(u64, u64)> {
    let at = ms(meta.modified().ok()?)?;
    Some((at, meta.created().ok().and_then(ms).unwrap_or(at)))
}

impl Tree {
    /// A tree under `root`, which may not exist, following what `rules` allow.
    pub fn new(root: PathBuf, rules: Rules) -> Tree {
        Tree {
            path: root,
            root: Folder::new(),
            rules,
            round: 0,
            looks: 0,
            looked_ms: None,
            stats: 0,
        }
    }

    /// Looks again where it can have changed and adds to `out` the files it went over whose
    /// modification time `want` accepts: every new file, those written lately, one share of the
    /// rest, and with `full` every file. True when something known is gone.
    pub fn look(
        &mut self,
        now_ms: u64,
        full: bool,
        want: &dyn Fn(u64) -> bool,
        out: &mut Vec<Seen>,
    ) -> bool {
        self.look_with(now_ms, full, want, &mut |seen| {
            out.push(Seen {
                path: seen.dir.join(seen.name),
                at_ms: seen.at_ms,
                len: seen.len,
                born_ms: seen.born_ms,
            });
        })
    }

    /// [`Tree::look`] handing each file to `out` as it is found, so that a caller that turns
    /// them into something else need not hold both lists.
    pub fn look_with(
        &mut self,
        now_ms: u64,
        full: bool,
        want: &dyn Fn(u64) -> bool,
        out: &mut dyn FnMut(SeenRef<'_>),
    ) -> bool {
        self.look_shared(now_ms, full, Share::Rounds, want, out)
    }

    /// [`Tree::look_with`] going over the `share` of the files not written lately in place
    /// of one in [`ROUNDS`].
    pub fn look_shared(
        &mut self,
        now_ms: u64,
        full: bool,
        share: Share<'_>,
        want: &dyn Fn(u64) -> bool,
        out: &mut dyn FnMut(SeenRef<'_>),
    ) -> bool {
        self.round = (self.round + 1) % ROUNDS;
        self.looks = self.looks.wrapping_add(1);
        let slots = Slots::since(self.looked_ms.replace(now_ms), now_ms);
        let mut look = Look {
            now_ms,
            full,
            round: self.round,
            looks: self.looks,
            slots,
            share,
            owned: false,
            rules: self.rules,
            want,
            out,
            stats: 0,
            removed: false,
        };
        // The buffer is the tree's own and goes back as it came, so its room is kept.
        let mut path = std::mem::take(&mut self.path);
        self.root.look(&mut path, 0, &mut look);
        self.path = path;
        self.stats += look.stats;
        look.removed
    }

    /// How many wanted files there are, as last read.
    pub fn count(&self) -> usize {
        self.root.total()
    }

    /// How many calls on files and folders the looks made so far.
    pub fn stats(&self) -> u64 {
        self.stats
    }
}

impl Folder {
    fn new() -> Folder {
        Folder {
            mtime: None,
            settled: false,
            names: Box::default(),
            count: 0,
            warm: Box::default(),
            subs: Box::default(),
        }
    }

    fn total(&self) -> usize {
        self.count + self.subs.iter().map(|(_, sub)| sub.total()).sum::<usize>()
    }

    /// Empties it, as a folder that is gone or cannot be read.
    fn clear(&mut self, look: &mut Look) {
        look.removed |= self.total() > 0;
        *self = Folder::new();
    }

    fn look(&mut self, path: &mut PathBuf, level: u8, look: &mut Look) {
        if let Some(name) = self.sole_below(level, look) {
            let kept = path.as_os_str().len();
            path.push(name);
            // Not following a link: a link there was not entered when the folder was read.
            if let Ok(meta) = fs::symlink_metadata(&*path)
                && meta.is_dir()
            {
                look.stats += 1;
                self.subs[0].1.look_at(path, level + 1, look, Ok(meta));
                cut(path, kept);
                return;
            }
            cut(path, kept);
        }
        look.stats += 1;
        let meta = fs::metadata(&*path);
        self.look_at(path, level, look, meta);
    }

    /// The name of the folder below that stands for this one, if it was read with that folder
    /// below it and long enough after its last change, and is not looked at in full.
    fn sole_below(&self, level: u8, look: &Look) -> Option<&'static str> {
        let name = (look.rules.sole)(level)?;
        match &*self.subs {
            [(below, _)] if self.settled && !look.full && **below == *name => Some(name),
            _ => None,
        }
    }

    /// [`Folder::look`] given the folder's own `meta`, already asked for and counted.
    fn look_at(
        &mut self,
        path: &mut PathBuf,
        level: u8,
        look: &mut Look,
        meta: io::Result<Metadata>,
    ) {
        let Ok(meta) = meta else {
            return self.clear(look);
        };
        let mtime = meta.modified().ok();
        if mtime.is_none() || mtime != self.mtime || !self.settled || look.full {
            self.read(path, level, look);
            self.mtime = mtime;
            self.settled = mtime
                .and_then(ms)
                .is_some_and(|t| look.now_ms.abs_diff(t) >= SETTLE_MS);
        } else {
            self.visit(path, level, look);
        }
    }

    /// Reads the folder's entries; stats the files not known, those warm, this look's share of
    /// the others, and, with `full`, every one.
    fn read(&mut self, path: &mut PathBuf, level: u8, look: &mut Look) {
        look.stats += 1;
        let Ok(entries) = fs::read_dir(&*path) else {
            return self.clear(look);
        };
        let old = std::mem::take(&mut self.names);
        let known: HashSet<&str> = old.split('/').collect();
        let warm = std::mem::take(&mut self.warm);
        let mut old_subs = std::mem::take(&mut self.subs).into_vec();
        let (mut subs, mut matched) = (Vec::new(), 0);
        let (mut names, mut count, mut keep) = (String::new(), 0, Vec::new());
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            let linked = kind.is_symlink() && (look.rules.link)(level, name) && {
                look.stats += 1;
                fs::metadata(entry.path()).is_ok_and(|m| m.is_dir())
            };
            if (kind.is_dir() || linked) && (look.rules.dir)(level, name) {
                let mut sub = match old_subs.binary_search_by(|(n, _)| (**n).cmp(name)) {
                    Ok(i) => {
                        matched += 1;
                        std::mem::replace(&mut old_subs[i].1, Folder::new())
                    }
                    Err(_) => Folder::new(),
                };
                look.enter(&mut sub, path, level, name);
                subs.push((Box::<str>::from(name), sub));
            } else if kind.is_file() && (look.rules.file)(level, name) {
                if count > 0 {
                    names.push('/');
                }
                names.push_str(name);
                count += 1;
                let warm_at = warm.binary_search_by(|w| (**w).cmp(name)).ok();
                if warm_at.is_some_and(|i| look.rests(i, warm.len())) {
                    keep.push(name.into());
                } else if look.full
                    || warm_at.is_some()
                    || !known.contains(name)
                    || look.due(level, name)
                {
                    look.stats += 1;
                    if let Ok(meta) = entry.metadata() {
                        note(path, name, &meta, look, &mut keep);
                    }
                }
            }
        }
        look.removed |= count < self.count || matched < old_subs.len();
        subs.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        self.subs = subs.into_boxed_slice();
        self.names = in_name_order(&names);
        self.count = count;
        self.warm = in_order(keep);
    }

    /// Stats the files written lately and this look's share of the others, and goes into the
    /// folders below.
    fn visit(&mut self, path: &mut PathBuf, level: u8, look: &mut Look) {
        let share: Vec<Box<str>> = self
            .names
            .split('/')
            .filter(|name| !name.is_empty() && look.due(level, name) && !has(&self.warm, name))
            .map(Box::from)
            .collect();
        let warm = std::mem::take(&mut self.warm);
        let mut keep = Vec::new();
        let kept = warm.len();
        for (index, name) in warm.into_vec().into_iter().enumerate() {
            if look.rests(index, kept) {
                keep.push(name);
            } else {
                self.touch(path, &name, look, &mut keep);
            }
        }
        for name in &share {
            self.touch(path, name, look, &mut keep);
        }
        self.warm = in_order(keep);
        for (name, sub) in &mut self.subs {
            look.enter(sub, path, level, name);
        }
    }

    /// Stats the file `name` and notes it; one that is gone is dropped from the names.
    fn touch(&mut self, path: &mut PathBuf, name: &str, look: &mut Look, keep: &mut Vec<Box<str>>) {
        look.stats += 1;
        let kept = path.as_os_str().len();
        path.push(name);
        let meta = fs::metadata(&*path);
        cut(path, kept);
        match meta {
            Ok(meta) if meta.is_file() => note(path, name, &meta, look, keep),
            _ => {
                look.removed = true;
                let kept: Vec<&str> = self.names.split('/').filter(|n| *n != name).collect();
                self.count = kept.len();
                self.names = kept.join("/").into_boxed_str();
            }
        }
    }
}

/// Takes `path` back to its first `len` bytes, the folder it was before a name was pushed on:
/// `pop` would also drop a trailing slash the path began with.
fn cut(path: &mut PathBuf, len: usize) {
    let mut bytes = std::mem::take(path).into_os_string().into_vec();
    bytes.truncate(len);
    *path = PathBuf::from(OsString::from_vec(bytes));
}

/// Whether `name` is among `warm`, which is in order.
fn has(warm: &[Box<str>], name: &str) -> bool {
    warm.binary_search_by(|w| (**w).cmp(name)).is_ok()
}

/// `joined`, names with a `/` between, in byte order: the order a folder's files have among a
/// ledger's paths, which a search of the ledger that starts where the last one ended takes
/// the most from. The order the disk lists them in is the order of their hashes.
fn in_name_order(joined: &str) -> Box<str> {
    let mut names: Vec<&str> = joined.split('/').collect();
    names.sort_unstable();
    names.join("/").into_boxed_str()
}

fn in_order(mut names: Vec<Box<str>>) -> Box<[Box<str>]> {
    names.sort_unstable();
    names.into_boxed_slice()
}

/// Passes the file `name` of the folder `path` on if `want` says so, and counts it as warm if
/// written lately.
fn note(path: &Path, name: &str, meta: &Metadata, look: &mut Look, keep: &mut Vec<Box<str>>) {
    let Some((at_ms, born_ms)) = times(meta) else {
        return;
    };
    if look.now_ms.abs_diff(at_ms) < WARM_MS {
        keep.push(name.into());
    }
    if (look.want)(at_ms) {
        (look.out)(SeenRef {
            dir: path,
            name,
            at_ms,
            len: meta.len(),
            born_ms,
        });
    }
}

#[cfg(test)]
mod path_tests;
#[cfg(test)]
mod sole_tests;
#[cfg(test)]
mod tests;
