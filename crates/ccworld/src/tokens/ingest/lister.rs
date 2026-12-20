//! The listing of the transcripts, kept between passes so that a pass of a quiet disk looks at
//! the few files that can have changed and not at every one of thousands.
//!
//! [`scan`] is the same listing made once, from nothing.
//!
//! Must not know: what is done with a listing, how the history is saved.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs::{self, DirEntry, Metadata};
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use super::FileMeta;
use super::file_meta::{Folder, Folders};
use crate::claude::transcript::tree::{Rules, SeenRef, Share, Tree};
use crate::claude::transcript::{all_agent_files, is_agent_file};

mod clean;

/// The longest between two checks that the files the history holds still exist, in
/// milliseconds. A removal that empties a folder's name is seen at once; one that a new file
/// hides in the same folder is found by this.
const PRUNE_MS: u64 = 600_000;

/// What the tree follows below the projects folder: `<project>/<session>.jsonl`, and the agent
/// files in `<project>/<session>/subagents` and the two levels of folders below it. A project
/// that is a link to a folder is followed, as the stateless [`scan`] does; no other link is.
const RULES: Rules = Rules {
    file: |level, name| match level {
        1 => Path::new(name).extension().is_some_and(|e| e == "jsonl"),
        3..=5 => is_agent_file(name),
        _ => false,
    },
    dir: |level, name| match level {
        0 | 1 | 3 | 4 => true,
        2 => name == "subagents",
        _ => false,
    },
    link: |level, _| level == 0,
    sole: |level| (level == 2).then_some("subagents"),
};

/// What a look found.
pub(super) struct Listing {
    /// The files to consider: every file when the look was whole, otherwise those that can
    /// have changed.
    pub files: Vec<FileMeta>,
    /// How many transcripts there are.
    pub found: usize,
    /// Whether the history's files that are gone should be looked for.
    pub prune: bool,
    /// Whether `files` is every transcript and not only those that can have changed.
    pub whole: bool,
}

/// The transcripts under one projects folder, as last looked at.
pub(super) struct Lister {
    projects: PathBuf,
    tree: Tree,
    pruned_ms: Option<u64>,
    /// The sessions that are live; `None` when nobody says.
    owned: Option<BTreeSet<String>>,
}

impl Lister {
    /// A lister of the transcripts under `projects`.
    pub(super) fn new(projects: PathBuf) -> Lister {
        Lister {
            tree: Tree::new(projects.clone(), RULES),
            projects,
            pruned_ms: None,
            owned: None,
        }
    }

    /// Says which sessions are live. Once said, a quiet file of any other is looked at once
    /// an hour; while `None`, any file may be a live session's and all are looked at alike.
    pub(super) fn own(&mut self, sessions: Option<BTreeSet<String>>) {
        self.owned = sessions;
    }

    /// How many transcripts there are, as last looked at.
    pub(super) fn count(&self) -> usize {
        self.tree.count()
    }

    /// The folder it lists.
    pub(super) fn projects(&self) -> &Path {
        &self.projects
    }

    /// Looks again; `whole` goes over every file, as a pass must after one that did not get
    /// through its files.
    pub(super) fn list(&mut self, now_ms: u64, whole: bool) -> Listing {
        // A normal look hands on about a sixth of the files, so room for all is kept for a whole one.
        let mut files = Vec::with_capacity(if whole { self.tree.count() } else { 0 });
        let Lister {
            projects,
            tree,
            owned,
            ..
        } = &mut *self;
        let owns = |level: u8, name: &str| {
            // A session's file and its folder lie side by side in the project's folder.
            level == 1
                && owned
                    .as_ref()
                    .is_some_and(|ids| ids.contains(name.strip_suffix(".jsonl").unwrap_or(name)))
        };
        let share = if owned.is_some() {
            Share::Hourly { owns: &owns }
        } else {
            Share::Rounds
        };
        let mut folders = Folders::default();
        let removed = tree.look_shared(now_ms, whole, share, &|_| true, &mut |seen| {
            files.extend(meta(projects, seen, &mut folders));
        });
        let due = self
            .pruned_ms
            .is_none_or(|at| now_ms.saturating_sub(at) >= PRUNE_MS);
        let prune = whole || removed || due;
        if prune {
            self.pruned_ms = Some(now_ms);
        }
        Listing {
            files,
            found: self.tree.count(),
            prune,
            whole,
        }
    }
}

/// The file `seen` is, by where it lies below the projects folder.
pub(super) fn meta(projects: &Path, seen: SeenRef<'_>, folders: &mut Folders) -> Option<FileMeta> {
    // The tree builds clean paths, so their parts are read from the bytes; any other path takes
    // the walk by components, which says what each path means.
    let Some(parts) = clean::split(projects, seen.dir, seen.name) else {
        return meta_by_components(projects, seen, folders);
    };
    let times = [seen.at_ms, seen.born_ms];
    let (dir, name) = (clean::path_of(parts.dir), OsStr::from_bytes(parts.name));
    if parts.deeper {
        let folder = folders.at(dir, std::str::from_utf8(parts.second).ok()?);
        return Some(FileMeta::of_subagent(&folder, name, seen.len, times));
    }
    FileMeta::of_session(&folders.at(dir, ""), name, seen.len, times)
}

/// [`meta`] for any path, read component by component.
fn meta_by_components(
    projects: &Path,
    seen: SeenRef<'_>,
    folders: &mut Folders,
) -> Option<FileMeta> {
    let path = seen.dir.join(seen.name);
    let mut parts = path.strip_prefix(projects).ok()?.components();
    let _project = parts.next()?;
    let Some(Component::Normal(second)) = parts.next() else {
        return None;
    };
    let times = [seen.at_ms, seen.born_ms];
    let (dir, name) = (path.parent()?, path.file_name()?);
    if parts.next().is_some() {
        let folder = folders.at(dir, second.to_str()?);
        return Some(FileMeta::of_subagent(&folder, name, seen.len, times));
    }
    FileMeta::of_session(&folders.at(dir, ""), name, seen.len, times)
}

/// Lists every transcript under `projects`: `<project>/<session>.jsonl` and the agent files
/// below `<project>/<session>/subagents`, found from the folders so that a subagent's file
/// whose session file is gone is still read. A folder that cannot be read lists nothing.
pub fn scan(projects: &Path) -> Vec<FileMeta> {
    let mut out = Vec::new();
    let Ok(projects) = fs::read_dir(projects) else {
        return out;
    };
    for project in projects.flatten() {
        let project = project.path();
        let Ok(entries) = fs::read_dir(&project) else {
            continue;
        };
        let folder = Folders::default().at(&project, "");
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_file() {
                out.extend(main_file(&folder, &entry));
            } else if kind.is_dir() {
                out.extend(agent_files(&entry.path()));
            }
        }
    }
    out
}

/// The file at `entry` if it is a session's own transcript, lying in `folder`.
fn main_file(folder: &Arc<Folder>, entry: &DirEntry) -> Option<FileMeta> {
    let name = entry.file_name();
    // Named first: most of what a project folder holds is not a transcript, and a stat of each
    // is the cost of a pass.
    FileMeta::session_of(&name)?;
    let meta = entry.metadata().ok()?;
    let times = [mtime_ms(&meta)?, born_ms(&meta)?];
    FileMeta::of_session(folder, &name, meta.len(), times)
}

/// The agent files of the session whose folder is `folder`.
fn agent_files(folder: &Path) -> Vec<FileMeta> {
    let Some(session) = folder.file_name().and_then(|n| n.to_str()) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    all_agent_files(&folder.join("subagents"), &mut found);
    let mut folders = Folders::default();
    let mut files = Vec::with_capacity(found.len());
    for (path, mtime_ms, len) in found {
        let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
            continue;
        };
        let born_ms = fs::metadata(&path)
            .ok()
            .and_then(|m| born_ms(&m))
            .unwrap_or(mtime_ms);
        let in_folder = folders.at(dir, session);
        files.push(FileMeta::of_subagent(
            &in_folder,
            name,
            len,
            [mtime_ms, born_ms],
        ));
    }
    files
}

/// When `meta`'s file was created, in milliseconds since the epoch, or its modification time
/// where the file system does not keep one.
fn born_ms(meta: &Metadata) -> Option<u64> {
    let born = meta
        .created()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| u64::try_from(d.as_millis()).ok());
    born.or_else(|| mtime_ms(meta))
}

/// The modification time of `meta`, in milliseconds since the epoch.
fn mtime_ms(meta: &Metadata) -> Option<u64> {
    let since = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since.as_millis()).ok()
}

#[cfg(test)]
mod tests;
