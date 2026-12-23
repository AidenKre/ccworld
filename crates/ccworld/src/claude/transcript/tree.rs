//! A remembered view of the transcript folders, looked at again only where something can have
//! changed. A folder's modification time changes when a file in it is made, removed or
//! renamed, but not when one grows; so a file written lately is looked at every time, and
//! the rest of a folder a part at a time ([`Share`]), so that no look has to stat thousands
//! of files at once.
//!
//! Must not know: what the files hold, which session they belong to, who asks.

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

mod folder;
mod share;

use folder::Folder;
pub(super) use folder::times;
pub use share::{ROUNDS, SWEEP_MS, Share, WARM_PER_LOOK};
use share::{Slots, turn};

/// A file not written for this long is looked at only with its share of a sweep.
pub const WARM_MS: u64 = 15 * 60_000;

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

/// Takes `path` back to its first `len` bytes, the folder it was before a name was pushed on:
/// `pop` would also drop a trailing slash the path began with.
fn cut(path: &mut PathBuf, len: usize) {
    let mut bytes = std::mem::take(path).into_os_string().into_vec();
    bytes.truncate(len);
    *path = PathBuf::from(OsString::from_vec(bytes));
}

#[cfg(test)]
mod path_tests;
#[cfg(test)]
mod sole_tests;
#[cfg(test)]
mod tests;
