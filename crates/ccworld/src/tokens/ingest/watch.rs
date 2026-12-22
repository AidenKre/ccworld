//! The transcripts of the live sessions, their subagents' included, looked at between the
//! passes over the whole tree so that a reply is counted within a second or so of being
//! written. Each look asks about a session's own file, its `subagents` folders and the agent
//! files written lately; the rest of an agent folder is left to the whole passes.
//!
//! Must not know: threads, the history file, how a live session is told from a dead one.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use super::file_meta::Folders;
use super::lister::meta;
use super::{Budget, Collector, FileMeta, Lister, Pass, Settings};
use crate::claude::transcript::tree::{Share, Tree};
use crate::claude::transcript::{AGENT_RULES, subagents_dir};
use crate::tokens::TryOffsetAt;

/// How long the files of a session that left are still looked at, in milliseconds, before
/// each is looked at one last time. Claude Code takes its pid file away about half a second
/// before its process ends, and may write to the transcript until then.
pub const LINGER_MS: u64 = 3_000;

/// The live sessions by id, each with the path of its own transcript where that is known.
pub type LiveSessions = BTreeMap<String, Option<PathBuf>>;

/// The files of one session.
struct Followed {
    /// The session's name in its project's folder.
    session: String,
    /// The agent files below its folder.
    agents: Tree,
    /// When the session left the live set; `None` while it is in it.
    left_ms: Option<u64>,
}

/// The live sessions and those that left a moment ago.
#[derive(Default)]
pub(super) struct Watch {
    /// The ids of the live sessions.
    ids: BTreeSet<String>,
    /// Their transcripts, by where each session's own lies.
    files: BTreeMap<PathBuf, Followed>,
}

/// Where the session of the transcript `path` lies under `projects`, as the listing names it,
/// and its name. A hook's path has its links resolved, so only the project's and the file's
/// names are taken from it.
fn placed(projects: &Path, path: &Path) -> Option<(PathBuf, String)> {
    let session = FileMeta::session_of(path.file_name()?)?;
    let project = path.parent()?.file_name()?.to_str()?;
    let file = projects.join(project).join(format!("{session}.jsonl"));
    Some((file, session.to_owned()))
}

/// The length and the times of `meta`: modification and creation, in milliseconds.
fn stamp(meta: &Metadata) -> Option<(u64, [u64; 2])> {
    let ms = |time: std::io::Result<std::time::SystemTime>| {
        let since = time.ok()?.duration_since(UNIX_EPOCH).ok()?;
        u64::try_from(since.as_millis()).ok()
    };
    let at = ms(meta.modified())?;
    Some((meta.len(), [at, ms(meta.created()).unwrap_or(at)]))
}

/// Whether `path` is a folder itself and not a link to one: the listing enters no link below
/// a project's folder.
fn is_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

impl Watch {
    /// Takes `live` as the sessions that are live at `now_ms`, under `projects`.
    fn set(&mut self, projects: &Path, live: &LiveSessions, now_ms: u64) {
        self.ids = live.keys().cloned().collect();
        let wanted: BTreeMap<PathBuf, String> = live
            .values()
            .flatten()
            .filter_map(|path| placed(projects, path))
            .collect();
        for (file, followed) in &mut self.files {
            if !wanted.contains_key(file) {
                followed.left_ms.get_or_insert(now_ms);
            }
        }
        for (file, session) in wanted {
            let followed = self.files.entry(file.clone()).or_insert_with(|| Followed {
                session,
                agents: Tree::new(subagents_dir(&file), AGENT_RULES),
                left_ms: None,
            });
            followed.left_ms = None;
        }
    }

    /// The sessions whose quiet files are still looked at as a live session's.
    pub(super) fn owned(&self) -> BTreeSet<String> {
        let followed = self.files.values().map(|f| f.session.clone());
        self.ids.iter().cloned().chain(followed).collect()
    }

    /// The files that may have been written since the look before: each session's own, the
    /// agent files new or written lately, and every file of a session whose time after
    /// leaving is up, which is then forgotten.
    fn look(&mut self, projects: &Path, now_ms: u64) -> Vec<FileMeta> {
        let mut out = Vec::new();
        let mut folders = Folders::default();
        self.files.retain(|file, followed| {
            let last = followed
                .left_ms
                .is_some_and(|left| now_ms.saturating_sub(left) >= LINGER_MS);
            let own = fs::symlink_metadata(file)
                .ok()
                .filter(Metadata::is_file)
                .and_then(|m| stamp(&m));
            if let (Some((len, times)), Some(dir), Some(name)) =
                (own, file.parent(), file.file_name())
            {
                out.extend(FileMeta::of_session(&folders.at(dir, ""), name, len, times));
            }
            let from = out.len();
            followed
                .agents
                .look_shared(now_ms, last, Share::Warm, &|_| true, &mut |seen| {
                    out.extend(meta(projects, seen, &mut folders));
                });
            if out.len() > from {
                let below = file.with_extension("");
                if !(is_folder(&below) && is_folder(&below.join(OsStr::new("subagents")))) {
                    out.truncate(from);
                }
            }
            !last
        });
        out
    }
}

impl Collector {
    /// Says which sessions are live at `now_ms`, with their transcripts under `projects`.
    /// From then on [`Collector::run_live`] looks at their files, and [`Collector::run`]
    /// looks at a quiet file of any other session once an hour.
    pub fn watch_live(&mut self, projects: &Path, live: &LiveSessions, now_ms: u64) {
        self.watch
            .get_or_insert_default()
            .set(projects, live, now_ms);
    }

    /// Whether the last pass read all it was given, without which [`Collector::run_live`]
    /// reads nothing until a whole pass has.
    pub fn settled(&self) -> bool {
        self.settled
    }

    /// Whether [`Collector::run_live`] has any file to look at.
    #[cfg(test)]
    fn watching(&self) -> bool {
        self.watch.as_ref().is_some_and(|w| !w.files.is_empty())
    }

    /// One pass over the live sessions' files that changed since they were last read, as
    /// [`Collector::run`] passes over the whole tree. `None` when nothing was to be read,
    /// and while that pass has not read all it was given: files are read oldest first only
    /// among those of one pass, so a first reading must not be overtaken.
    pub fn run_live(
        &mut self,
        settings: &Settings,
        budget: &Budget,
        now_ms: u64,
        offset_at: TryOffsetAt,
        clock: &dyn Fn() -> u64,
    ) -> std::io::Result<Option<Pass>> {
        let Some(watch) = self.watch.as_mut().filter(|_| self.settled) else {
            return Ok(None);
        };
        let mut files = watch.look(&settings.paths.projects_dir(), now_ms);
        files.retain(|file| !self.current(file));
        if files.is_empty() {
            return Ok(None);
        }
        // A file the last whole pass did not know is not in its count.
        let found = self
            .lister
            .as_ref()
            .map_or(0, Lister::count)
            .max(files.len());
        let part = super::pass::Part {
            files: &files,
            found,
            prune: false,
            whole: false,
            fold: false,
        };
        self.run_part(&part, settings, budget, now_ms, offset_at, clock)
            .map(Some)
    }
}

#[cfg(test)]
mod tests;
