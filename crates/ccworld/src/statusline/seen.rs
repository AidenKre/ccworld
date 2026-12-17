//! The snapshots a scan of the statusline directory read, kept with the stat each file had, so
//! that the next scan reads again only the files that changed. Each snapshot is written by a
//! rename, so a rewritten file has a new inode as well as a new time.
//!
//! Must not know: what a snapshot holds beyond its decoding.

use super::{MAX_SNAPSHOT, decode_snapshot};
use crate::claude::statusline_input::StatuslineSnapshot;
use crate::sys;
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

/// What of a file's stat tells that it was written since: its inode, length and the two times
/// it records changes by.
type Stat = (u64, u64, (i64, i64), (i64, i64));

/// One file as it was read: `None` as its stat when it is not a regular file, which is read
/// again every scan; `None` as its snapshot when the text is not a snapshot.
struct Read {
    stat: Option<Stat>,
    snapshot: Option<StatuslineSnapshot>,
}

/// The files of the statusline directory read so far.
#[derive(Default)]
pub struct Seen {
    files: BTreeMap<PathBuf, Read>,
    reads: u64,
}

impl Seen {
    /// How many files were read, not taken from what was kept, so far.
    pub fn reads(&self) -> u64 {
        self.reads
    }

    /// Begins a scan: files it finds unchanged are taken from here, and those it does not
    /// find are forgotten when it finishes.
    pub(super) fn start(&mut self) -> Scan<'_> {
        let before = std::mem::take(&mut self.files);
        Scan {
            seen: self,
            before,
            found: BTreeMap::new(),
        }
    }
}

/// A scan of the directory in progress.
pub(super) struct Scan<'a> {
    seen: &'a mut Seen,
    before: BTreeMap<PathBuf, Read>,
    found: BTreeMap<PathBuf, Read>,
}

impl Scan<'_> {
    /// The snapshot in the file at `path`, as [`sys::read_capped`] and [`decode_snapshot`]
    /// give it, from what was kept when the file's stat is the same; `None` for a file that
    /// cannot be read or holds none.
    pub(super) fn snapshot(&mut self, path: PathBuf) -> Option<&StatuslineSnapshot> {
        let stat = fs::symlink_metadata(&path)
            .ok()
            .filter(fs::Metadata::is_file)
            .map(|m| {
                (
                    m.ino(),
                    m.len(),
                    (m.mtime(), m.mtime_nsec()),
                    (m.ctime(), m.ctime_nsec()),
                )
            });
        let kept = self
            .before
            .remove(&path)
            .filter(|k| stat.is_some() && k.stat == stat);
        let read = if let Some(read) = kept {
            read
        } else {
            let Ok(Some(text)) = sys::read_capped(&path, MAX_SNAPSHOT) else {
                return None;
            };
            self.seen.reads += 1;
            Read {
                stat,
                snapshot: decode_snapshot(&text),
            }
        };
        self.found.entry(path).or_insert(read).snapshot.as_ref()
    }

    /// Ends the scan: the files it found are what the next one starts from.
    pub(super) fn finish(self) {
        self.seen.files = self.found;
    }
}
