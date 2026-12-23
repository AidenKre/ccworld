//! One folder of a tree as last read, and the reading and looking again of it.
//!
//! Must not know: what the files hold, which session they belong to, who asks.

use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::{Look, SeenRef, WARM_MS, cut, ms};

/// A folder changed this lately may change again within its clock's granularity, so it is read
/// again at the next look.
const SETTLE_MS: u64 = 2_000;

/// One folder as last read. Packed, because a tree holds thousands: a folder with nothing
/// below it and nothing written lately owns two small strings and no other allocation, and
/// the path comes from the parent at each look and is not kept.
pub(super) struct Folder {
    /// Its modification time when read; `None` before the first read.
    mtime: Option<SystemTime>,
    /// Read long enough after its last change to be trusted.
    settled: bool,
    /// The names of its wanted files, joined by `/`, which no name holds.
    pub(super) names: Box<str>,
    /// How many names there are.
    count: usize,
    /// The files written within [`WARM_MS`] when last looked at, in order.
    warm: Box<[Box<str>]>,
    /// The folders below, in order of their names.
    subs: Box<[(Box<str>, Folder)]>,
}

impl Folder {
    pub(super) fn new() -> Folder {
        Folder {
            mtime: None,
            settled: false,
            names: Box::default(),
            count: 0,
            warm: Box::default(),
            subs: Box::default(),
        }
    }

    pub(super) fn total(&self) -> usize {
        self.count + self.subs.iter().map(|(_, sub)| sub.total()).sum::<usize>()
    }

    /// Empties it, as a folder that is gone or cannot be read.
    fn clear(&mut self, look: &mut Look) {
        look.removed |= self.total() > 0;
        *self = Folder::new();
    }

    pub(super) fn look(&mut self, path: &mut PathBuf, level: u8, look: &mut Look) {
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

/// `meta`'s modification time and creation time in milliseconds since the epoch.
pub(in crate::claude::transcript) fn times(meta: &Metadata) -> Option<(u64, u64)> {
    let at = ms(meta.modified().ok()?)?;
    Some((at, meta.created().ok().and_then(ms).unwrap_or(at)))
}

/// Whether `name` is among `warm`, which is in order.
fn has(warm: &[Box<str>], name: &str) -> bool {
    warm.binary_search_by(|w| (**w).cmp(name)).is_ok()
}

/// `joined`, names with a `/` between, in byte order: the order a folder's files have among a
/// ledger's paths, which a search of the ledger that starts where the last one ended takes
/// the most from. The order the disk lists them in is the order of their hashes.
pub(super) fn in_name_order(joined: &str) -> Box<str> {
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
