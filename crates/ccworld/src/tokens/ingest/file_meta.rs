//! One transcript file of a listing, kept small: thousands are held at once during the first
//! reading, and each block a listing leaves live at that moment raises the program's peak.
//!
//! A folder's path is held once and shared by its files; a file holds its own name, inline
//! when short, and its session is read out of the name or of the folder, never kept twice.
//!
//! Must not know: how a listing is made, what is read from a file.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The extension of a session's own transcript, with its dot.
const SUFFIX: &str = ".jsonl";

/// The longest file name held in the file's own record. Names are 42 bytes for a session's
/// file and about 30 for a subagent's; longer ones take a block of their own.
const INLINE: usize = 46;

/// A folder that holds listed files.
#[derive(Debug, PartialEq, Eq)]
pub struct Folder {
    /// Where it is.
    path: PathBuf,
    /// The session whose folder it is or lies below, for the folders of a subagent's files;
    /// empty for a project's own folder.
    session: Box<str>,
}

/// A file's name, inline when it fits.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Name {
    /// Its bytes and how many of them there are.
    Inline(u8, [u8; INLINE]),
    /// A name too long for that.
    Heap(Box<OsStr>),
}

impl Name {
    fn new(name: &OsStr) -> Name {
        let from = name.as_bytes();
        let mut bytes = [0; INLINE];
        match (bytes.get_mut(..from.len()), u8::try_from(from.len())) {
            (Some(to), Ok(len)) => {
                to.copy_from_slice(from);
                Name::Inline(len, bytes)
            }
            _ => Name::Heap(name.into()),
        }
    }

    fn as_os_str(&self) -> &OsStr {
        match self {
            Name::Inline(len, bytes) => {
                OsStr::from_bytes(bytes.get(..usize::from(*len)).unwrap_or_default())
            }
            Name::Heap(name) => name,
        }
    }
}

/// Hands out the folder of each file: the same one for files of one kind (a session's own or
/// a subagent's) that lie in the same folder, whatever files of the other kind come between.
#[derive(Default)]
pub(super) struct Folders {
    /// The last project folder handed out, for session files.
    project: Option<Arc<Folder>>,
    /// The last subagent folder handed out, for subagent files.
    subagent: Option<Arc<Folder>>,
}

impl Folders {
    /// The folder at `path` that belongs to `session`.
    pub(super) fn at(&mut self, path: &Path, session: &str) -> Arc<Folder> {
        let slot = if session.is_empty() {
            &mut self.project
        } else {
            &mut self.subagent
        };
        if let Some(last) = slot
            && (last.path.as_os_str() == path.as_os_str() || last.path == path)
            && *last.session == *session
        {
            return Arc::clone(last);
        }
        let made = Arc::new(Folder {
            path: path.to_owned(),
            session: session.into(),
        });
        *slot = Some(Arc::clone(&made));
        made
    }
}

/// One transcript file as the last listing found it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMeta {
    /// The folder it lies in.
    folder: Arc<Folder>,
    /// Its name in that folder.
    name: Name,
    /// It is a subagent's own file.
    pub subagent: bool,
    /// Its length in bytes.
    pub len: u64,
    /// Its modification time, in milliseconds since the epoch.
    pub mtime_ms: u64,
    /// When it was created, in milliseconds since the epoch; its modification time where the
    /// file system does not say.
    pub born_ms: u64,
}

impl FileMeta {
    /// The session a file called `name` is the transcript of, if it is one: the name without
    /// `.jsonl`, which must be UTF-8 and not empty.
    pub(super) fn session_of(name: &OsStr) -> Option<&str> {
        let session = name.to_str()?.strip_suffix(SUFFIX)?;
        (!session.is_empty()).then_some(session)
    }

    /// A session's own transcript, `<session>.jsonl`, in a project's `folder`; `None` where
    /// the name is not that or the session is not UTF-8.
    pub(super) fn of_session(
        folder: &Arc<Folder>,
        name: &OsStr,
        len: u64,
        times: [u64; 2],
    ) -> Option<FileMeta> {
        FileMeta::session_of(name)?;
        Some(FileMeta {
            folder: Arc::clone(folder),
            name: Name::new(name),
            subagent: false,
            len,
            mtime_ms: times[0],
            born_ms: times[1],
        })
    }

    /// A subagent's file in `folder`, whose session is the folder's.
    pub(super) fn of_subagent(
        folder: &Arc<Folder>,
        name: &OsStr,
        len: u64,
        times: [u64; 2],
    ) -> FileMeta {
        FileMeta {
            folder: Arc::clone(folder),
            name: Name::new(name),
            subagent: true,
            len,
            mtime_ms: times[0],
            born_ms: times[1],
        }
    }

    /// Where it is, put together from its folder and its name.
    pub fn path(&self) -> PathBuf {
        self.folder.path.join(self.name.as_os_str())
    }

    /// The folder it lies in and its name there, to tell the file without building its path.
    pub(super) fn parts(&self) -> (&Path, &OsStr) {
        (&self.folder.path, self.name.as_os_str())
    }

    /// The session it belongs to: the file's name without its extension, or for a subagent's
    /// file the session's folder.
    pub fn session(&self) -> &str {
        if self.subagent {
            return &self.folder.session;
        }
        FileMeta::session_of(self.name.as_os_str()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
