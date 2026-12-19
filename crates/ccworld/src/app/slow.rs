//! Slow jobs, run off the main loop: plan usage, the hooks flag, compaction points and
//! pruning of old state files. Each reads a file only when its modification time or length
//! changed.
//!
//! Must not know: file formats, escape bytes.

use crate::claude::compact::{
    PointInputs, catalog_window, compaction_point, read_settings, settings_paths,
};
use crate::claude::settings::read_hooks_installed;
use crate::events::reader::{PruneRule, prune_dir};
use crate::model::types::{Usage, UsageWindow};
use crate::paths::Paths;
use crate::statusline::{Seen, latest_usage_seen};
use crate::sys::ensure_private_dir;
use ccworld_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Event and statusline files of dead sessions older than this are deleted.
pub const PRUNE_AGE_MS: u64 = 24 * 3600 * 1000;
/// How long a model's window from the catalog is trusted.
pub const CATALOG_TTL_MS: u64 = 300_000;
/// Directory entries `prune_dir` looks at per call.
const PRUNE_ENTRIES: usize = 1024;

/// A file's modification time and length: it changed if either did.
type Stamp = (SystemTime, u64);

/// One session whose compaction point is wanted.
pub struct PointQuery<'a> {
    /// Session id.
    pub id: &'a str,
    /// The session's working directory, where project settings live.
    pub cwd: &'a Path,
    /// Model id as the session reports it.
    pub model: Option<&'a str>,
    /// `preTokens` of the session's last auto-compaction, if any.
    pub calibrated: Option<u64>,
}

/// Everything a point is computed from; equal keys give equal points.
#[derive(PartialEq, Eq)]
struct PointKey {
    /// Working directory.
    cwd: PathBuf,
    /// Model id.
    model: Option<String>,
    /// Calibration.
    calibrated: Option<u64>,
    /// Window from the catalog.
    window: Option<u64>,
    /// Stamps of the user, project and local settings files.
    stamps: [Option<Stamp>; 3],
}

/// The slow jobs and the caches that keep them cheap.
pub struct Slow {
    /// Where the files are.
    paths: Paths,
    /// The user that must own a state directory before it is pruned.
    uid: u32,
    /// The running binary, whose hooks count as ccworld's under any name; empty when unknown.
    exe: String,
    /// Parsed settings files by path with the stamp they were read at.
    files: BTreeMap<PathBuf, (SystemTime, u64, Option<Value>)>,
    /// The hooks flag with the stamp of the file it was read from.
    hooks: Option<(Stamp, bool)>,
    /// Catalog windows by model with the time they were looked up.
    catalog: BTreeMap<String, (u64, Option<u64>)>,
    /// Last point by session id with the inputs it came from.
    points: BTreeMap<String, (PointKey, Option<u64>)>,
    /// Settings files parsed so far.
    parses: u64,
    /// The newest usage with the stamp of the snapshot directory it was read at.
    usage: Option<(Stamp, Option<Usage>)>,
    /// Snapshot directory scans so far.
    scans: u64,
    /// The snapshot files the scans read, so that a scan reads only those that changed.
    seen: Seen,
}

/// The stamp of the file at `path`; `None` when it cannot be stat-ed.
fn stamp(path: &Path) -> Option<Stamp> {
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// Empties `w` when it resets at or before `now_ms`.
fn drop_stale(w: &mut Option<UsageWindow>, now_ms: u64) {
    if w.as_ref()
        .is_some_and(|w| w.resets_at_s.saturating_mul(1000) <= now_ms)
    {
        *w = None;
    }
}

impl Slow {
    /// A job runner for the files under `paths`, with empty caches, pruning only directories
    /// private to `uid`.
    pub fn new(paths: Paths, uid: u32) -> Slow {
        Slow {
            paths,
            uid,
            exe: String::new(),
            files: BTreeMap::new(),
            hooks: None,
            catalog: BTreeMap::new(),
            points: BTreeMap::new(),
            parses: 0,
            usage: None,
            scans: 0,
            seen: Seen::default(),
        }
    }

    /// This runner with `exe`, the running binary, also recognised as ccworld in the hooks.
    #[must_use]
    pub fn with_exe(mut self, exe: &str) -> Slow {
        self.exe = exe.to_string();
        self
    }

    /// The plan usage from the statusline snapshots, as [`latest_usage_seen`] reads it, without
    /// windows that reset at or before `now_ms`; `None` when no snapshot or no live window is left.
    pub fn usage(&mut self, now_ms: u64) -> Option<Usage> {
        let dir = self.paths.statusline_dir();
        // Snapshots are replaced by rename, which always changes the directory's mtime.
        let Some(now) = stamp(&dir) else {
            self.usage = None;
            return None;
        };
        let cached = self.usage.as_ref().filter(|(seen, _)| *seen == now);
        let mut usage = if let Some((_, usage)) = cached {
            usage.clone()?
        } else {
            self.scans += 1;
            let usage = latest_usage_seen(&dir, &mut self.seen).map(|(u, _)| u);
            self.usage = Some((now, usage.clone()));
            usage?
        };
        drop_stale(&mut usage.five_hour, now_ms);
        drop_stale(&mut usage.seven_day, now_ms);
        (usage.five_hour.is_some() || usage.seven_day.is_some()).then_some(usage)
    }

    /// Whether ccworld's hooks are in the user's settings and not switched off by
    /// `disableAllHooks`; the file is parsed again only when its stamp changed.
    pub fn hooks_installed(&mut self) -> bool {
        let path = self.paths.settings_file();
        let Some(now) = stamp(&path) else {
            self.hooks = None;
            return false;
        };
        if let Some((seen, flag)) = self.hooks
            && seen == now
        {
            return flag;
        }
        self.parses += 1;
        let flag = read_hooks_installed(&path, &self.exe);
        self.hooks = Some((now, flag));
        flag
    }

    /// The settings object at `path`, parsed only when `now` differs from the cached stamp.
    fn settings(&mut self, path: &Path, now: Option<Stamp>) -> Option<Value> {
        let Some((mtime, len)) = now else {
            self.files.remove(path);
            return None;
        };
        if let Some((m, l, v)) = self.files.get(path)
            && (*m, *l) == (mtime, len)
        {
            return v.clone();
        }
        self.parses += 1;
        let value = read_settings(path);
        self.files
            .insert(path.to_path_buf(), (mtime, len, value.clone()));
        value
    }

    /// The window of `model` from the catalog, looked up at most once per [`CATALOG_TTL_MS`].
    fn window(&mut self, model: &str, now_ms: u64) -> Option<u64> {
        if let Some(&(at, w)) = self.catalog.get(model)
            && now_ms.saturating_sub(at) < CATALOG_TTL_MS
        {
            return w;
        }
        let w = catalog_window(&self.paths.catalog_dir(), model);
        self.catalog.insert(model.to_string(), (now_ms, w));
        w
    }

    /// The compaction point of each session that has one, by id. A point is recomputed only
    /// when its model, calibration, catalog window or settings files changed. Sessions not
    /// in `sessions` are forgotten.
    pub fn points(&mut self, sessions: &[PointQuery], now_ms: u64) -> BTreeMap<String, u64> {
        let mut old = std::mem::take(&mut self.points);
        let mut out = BTreeMap::new();
        let mut used: BTreeSet<PathBuf> = BTreeSet::new();
        for q in sessions {
            let files = settings_paths(&self.paths.claude_dir, q.cwd);
            let key = PointKey {
                cwd: q.cwd.to_path_buf(),
                model: q.model.map(str::to_string),
                calibrated: q.calibrated,
                window: q.model.and_then(|m| self.window(m, now_ms)),
                stamps: [stamp(&files[0]), stamp(&files[1]), stamp(&files[2])],
            };
            let point = match old.remove(q.id) {
                Some((k, p)) if k == key => p,
                _ => {
                    let settings: Vec<Value> = files
                        .iter()
                        .zip(key.stamps)
                        .filter_map(|(f, s)| self.settings(f, s))
                        .collect();
                    compaction_point(&PointInputs {
                        model: q.model,
                        settings: &settings,
                        catalog_window: key.window,
                        calibrated: q.calibrated,
                    })
                }
            };
            used.extend(files);
            if let Some(p) = point {
                out.insert(q.id.to_string(), p);
            }
            self.points.insert(q.id.to_string(), (key, point));
        }
        self.files.retain(|p, _| used.contains(p));
        out
    }

    /// Deletes the event and statusline files of sessions not in `keep` untouched for
    /// [`PRUNE_AGE_MS`]; returns how many went. Deletes nothing while `<claude>/sessions`
    /// cannot be read, and skips a directory that is missing or fails [`ensure_private_dir`]
    /// for the runner's uid, such as a link.
    pub fn prune(&mut self, keep: &BTreeSet<String>, now_ms: u64) -> usize {
        // Without the session files no pid is probed, so `keep` comes out empty and a running
        // session's files would go like an ended one's.
        if fs::read_dir(self.paths.sessions_dir()).is_err() {
            return 0;
        }
        let rule = PruneRule {
            keep,
            max_age_ms: PRUNE_AGE_MS,
            live: &BTreeSet::new(),
            live_max_age_ms: PRUNE_AGE_MS,
            max_entries: PRUNE_ENTRIES,
        };
        // The clock as the offset moves each prune on to files the last one did not reach.
        // A missing directory has nothing to prune, so it is not made here.
        [self.paths.events_dir(), self.paths.statusline_dir()]
            .iter()
            .filter(|dir| {
                fs::symlink_metadata(dir).is_ok() && ensure_private_dir(dir, self.uid).is_ok()
            })
            .map(|dir| prune_dir(dir, &rule, now_ms, now_ms).unwrap_or(0))
            .sum()
    }

    /// Settings files parsed so far.
    pub fn parses(&self) -> u64 {
        self.parses
    }

    /// Times the snapshot directory was read and decoded so far (tests).
    pub fn scans(&self) -> u64 {
        self.scans
    }

    /// Snapshot files read, not taken from the last scan, so far (tests).
    pub fn snapshot_reads(&self) -> u64 {
        self.seen.reads()
    }
}

#[cfg(test)]
mod tests;
