//! Polls every source of session data into a `Snapshot` on a schedule that keeps ccworld
//! light; never sees the terminal.
//!
//! Must not know: file formats, escape bytes, focus.

use crate::app::marks::{Job, Marks, mark};
use crate::app::slow::{PointQuery, Slow};
use crate::claude::sessions::{SessionFile, SessionReader, transcript_candidates};
use crate::claude::transcript::{TranscriptFacts, TranscriptReader};
use crate::events::name::HookEvent;
use crate::events::reader::EventReader;
use crate::events::{EventLine, valid_session_id};
use crate::keeper_adopt;
use crate::keeper_launch::MARK;
use crate::model::types::{Snapshot, Usage};
use crate::paths::Paths;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use ccworld_term::tab::{Launched, last_launch};

mod keeper;
mod liveness;

pub use liveness::{Ask, Pending};

/// Finds when each of `pids` started: `(pids, now_s)` gives pid to start second, or `None`
/// when the probe itself failed and so says nothing about any process.
pub type Probe = Box<dyn FnMut(&[u32], u64) -> Option<BTreeMap<u32, u64>>>;

/// Milliseconds between liveness probes when each costs a `ps`.
pub const LIVENESS_MS_PS: u64 = 10_000;
/// Milliseconds between liveness probes when `/proc` answers.
pub const LIVENESS_MS_PROC: u64 = 1_000;

/// Milliseconds between reads of the session directory and the transcripts.
pub const FILES_MS: u64 = 1_000;
/// Milliseconds between the usage, hooks flag and point jobs.
pub const SLOW_MS: u64 = 5_000;
/// Milliseconds between prunes of old state files.
const PRUNE_MS: u64 = 60_000;
/// Probes in a row that may fail before the last answer is given up on: `ps` that hangs on
/// every call must not keep a dead session on screen for ever (R10).
const PROBE_FAILURE_LIMIT: u32 = 3;
/// Bytes of each event file replayed at start.
const EVENT_REPLAY: u64 = 1 << 20;
/// Bytes of each transcript replayed when it is first followed.
const TRANSCRIPT_REPLAY: u64 = 2 << 20;
/// Polls after a `SessionEnd` line that read the session directory again. Claude Code removes the
/// pid file within milliseconds of that hook, measured on either side of its line, so the first
/// read can still find it; three ticks cover that without waiting for the next 1 s read.
const END_REREADS: u8 = 3;

/// True when a job last run at `last` is due at `now` after `every` ms; a clock that went back
/// makes it due.
fn due(last: Option<u64>, now: u64, every: u64) -> bool {
    last.is_none_or(|l| now < l || now - l >= every)
}

/// `path` without `.` and `..` components, resolved by text alone.
fn clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// The sources of one fleet and what they remember between polls.
pub struct Sources {
    /// Where the files are.
    paths: Paths,
    /// Follows the event files.
    events: EventReader,
    /// One reader per live session, by session id.
    transcripts: BTreeMap<String, TranscriptReader>,
    /// Transcript paths the hooks reported, by session id.
    hook_paths: BTreeMap<String, PathBuf>,
    /// Reads the session directory, opening only the files that changed.
    reader: SessionReader,
    /// Session files as last read.
    files: Vec<SessionFile>,
    /// Pids of live processes as last probed.
    alive: BTreeSet<u32>,
    /// When each probed process started, in seconds, as last probed.
    starts: BTreeMap<u32, u64>,
    /// The keeper's last launch, as read with the session directory.
    launch: Option<Launched>,
    /// The file that names a keeper started outside ccworld, as the settings say.
    adopt_file: Option<PathBuf>,
    /// The session id on its first line, as read with the session directory.
    adopted_id: Option<String>,
    /// Finds process start times.
    probe: Probe,
    /// Starts a periodic probe without waiting for it; `None` when `probe` is asked instead.
    ask: Option<Ask>,
    /// The probe `ask` started that has not answered.
    pending: Option<Pending>,
    /// How many probes in a row failed to run.
    probe_failures: u32,
    /// True when a probe is as cheap as reading `/proc`.
    cheap_probe: bool,
    /// The slow jobs.
    slow: Slow,
    /// When the session directory was last read.
    files_at: Option<u64>,
    /// Polls still to read the session directory because a session ended.
    rereads: u8,
    /// When liveness was last probed.
    probe_at: Option<u64>,
    /// When the slow jobs last ran.
    slow_at: Option<u64>,
    /// When old files were last pruned.
    prune_at: Option<u64>,
    /// Plan usage from the last slow run.
    usage: Option<Usage>,
    /// Hooks flag from the last slow run.
    hooks_installed: bool,
    /// Points from the last slow run.
    points: BTreeMap<String, u64>,
    /// Where each job's time is recorded; `None` unless somebody measures.
    marks: Option<Marks>,
}

impl Sources {
    /// Sources reading under `paths`. `probe` answers liveness; `cheap_probe` says it reads
    /// `/proc` and so may run every second.
    pub fn new(paths: Paths, probe: Probe, cheap_probe: bool, slow: Slow) -> Sources {
        Sources {
            events: EventReader::new(paths.events_dir(), EVENT_REPLAY),
            paths,
            transcripts: BTreeMap::new(),
            hook_paths: BTreeMap::new(),
            reader: SessionReader::default(),
            files: Vec::new(),
            alive: BTreeSet::new(),
            starts: BTreeMap::new(),
            launch: None,
            adopt_file: None,
            adopted_id: None,
            probe,
            ask: None,
            pending: None,
            probe_failures: 0,
            cheap_probe,
            slow,
            files_at: None,
            rereads: 0,
            probe_at: None,
            slow_at: None,
            prune_at: None,
            usage: None,
            hooks_installed: false,
            points: BTreeMap::new(),
            marks: None,
        }
    }

    /// Records the time of each job that runs from now on in `marks`.
    pub fn mark_jobs(&mut self, marks: Marks) {
        self.marks = Some(marks);
    }

    /// Names the file whose first line is the id of a keeper started outside ccworld, or none.
    /// It is read with the session directory, so each refresh sees what it holds then; a new
    /// name is read at the next poll.
    pub fn adopt_from(&mut self, file: Option<&Path>) {
        if self.adopt_file.as_deref() != file {
            self.adopt_file = file.map(Path::to_path_buf);
            self.files_at = None;
        }
    }

    /// Event tails and transcript readers held.
    pub fn sizes(&self) -> (usize, usize) {
        (self.events.tracked(), self.transcripts.len())
    }

    /// Transcript paths the hooks named and compaction points held, for the soak test.
    pub fn cache_sizes(&self) -> (usize, usize) {
        (self.hook_paths.len(), self.points.len())
    }

    /// Runs the jobs that are due at `now_ms` and returns what they found. The first poll runs
    /// all of them. Only the live sessions are listed, and only transcript facts that changed
    /// are included. `focused` is left empty.
    pub fn poll(&mut self, now_ms: u64) -> Snapshot {
        let (events, transcripts) = self.read(now_ms);
        self.run_slow(now_ms);
        self.snapshot(now_ms, events, transcripts)
    }

    /// The sessions for a reader that looks once: as [`Sources::poll`] finds them, but with
    /// liveness probed before the events are read, so every live session's events are in this
    /// one answer. The slow jobs do not run: no usage, hooks flag or points, and nothing is
    /// pruned, so no file is written or removed.
    pub fn glance(&mut self, now_ms: u64) -> Snapshot {
        // The event reader skips a quiet file unless its session is known to be live, and one
        // look gets no later poll to read it in.
        self.read_files();
        self.probe_liveness(now_ms, true);
        let (events, transcripts) = self.read(now_ms);
        self.snapshot(now_ms, events, transcripts)
    }

    /// The live sessions by id, each with its transcript: the one a hook named last, or else
    /// the one followed; `None` while there is none.
    pub fn live_transcripts(&self) -> BTreeMap<&str, Option<&Path>> {
        self.live_files()
            .map(|f| {
                let id = f.session_id.as_str();
                let named = self.hook_paths.get(id).map(PathBuf::as_path);
                let path = named.or_else(|| self.transcripts.get(id).map(TranscriptReader::path));
                (id, path)
            })
            .collect()
    }

    /// True when the last liveness probe could not run, so an empty list of sessions says
    /// nothing about which are running.
    pub fn probe_failed(&self) -> bool {
        self.probe_failures > 0
    }

    /// Runs the session file, event, liveness and transcript jobs that are due; returns the new
    /// events and the changed transcript facts.
    fn read(&mut self, now_ms: u64) -> (Vec<EventLine>, BTreeMap<String, TranscriptFacts>) {
        let files_due = due(self.files_at, now_ms, FILES_MS) || self.rereads > 0;
        let mut force_probe = false;
        if files_due {
            let _mark = mark(self.marks.as_ref(), Job::SessionFiles);
            force_probe = self.read_files();
            self.files_at = Some(now_ms);
            self.rereads = self.rereads.saturating_sub(1);
        }
        let marked = mark(self.marks.as_ref(), Job::Events);
        let live = self.live_ids();
        let events = self.events.poll(now_ms, &live);
        drop(marked);
        if events.iter().any(|e| e.event == HookEvent::SessionEnd) {
            // The ended session's pid file goes with its process, which outlives the hook, so
            // the probe below finds it alive; the file's absence is what ends it sooner.
            let _mark = mark(self.marks.as_ref(), Job::SessionFiles);
            force_probe = true;
            self.read_files();
            self.rereads = END_REREADS;
        }
        self.probe_liveness(now_ms, force_probe);
        // After the probe: before it `alive` can still be empty, and a path held for a session
        // that is not live would outlive it (R60: structures bounded by live sessions).
        let live = self.live_ids();
        for e in events.iter().filter(|e| live.contains(&e.session_id)) {
            self.note_transcript_path(&e.session_id, e.transcript_path.as_deref());
        }
        let mut transcripts = BTreeMap::new();
        if files_due || force_probe {
            let _mark = mark(self.marks.as_ref(), Job::Transcripts);
            self.follow_transcripts(now_ms, &mut transcripts);
        }
        (events, transcripts)
    }

    /// What is held now, with this poll's `events` and `transcripts`.
    fn snapshot(
        &self,
        now_ms: u64,
        events: Vec<EventLine>,
        transcripts: BTreeMap<String, TranscriptFacts>,
    ) -> Snapshot {
        let sessions: Vec<SessionFile> = self.live_files().cloned().collect();
        let adopted = self
            .adopted_id
            .as_deref()
            .and_then(|id| keeper_adopt::pid_of(id, &sessions));
        let launched = || keeper::keeper_pid(self.launch.as_ref(), &sessions, &self.starts);
        Snapshot {
            now_ms,
            keeper: adopted.or_else(launched),
            adopted: adopted.is_some(),
            sessions,
            events,
            transcripts,
            dead: self.dead_ids(),
            usage: self.usage.clone(),
            hooks_installed: self.hooks_installed,
            points: self.points.clone(),
            focused: BTreeSet::new(),
        }
    }

    /// Reads the session directory; true when a pid appeared that was not there before.
    fn read_files(&mut self) -> bool {
        let before: BTreeSet<u32> = self.files.iter().map(|f| f.pid).collect();
        self.files = self.reader.read(&self.paths.sessions_dir());
        self.launch = last_launch(&self.paths.state_dir, MARK);
        self.adopted_id = self
            .adopt_file
            .as_deref()
            .and_then(keeper_adopt::session_id);
        self.files.iter().any(|f| !before.contains(&f.pid))
    }

    /// The session files whose process is alive.
    fn live_files(&self) -> impl Iterator<Item = &SessionFile> {
        self.files.iter().filter(|f| self.alive.contains(&f.pid))
    }

    /// Ids of the live sessions.
    fn live_ids(&self) -> BTreeSet<String> {
        self.live_files().map(|f| f.session_id.clone()).collect()
    }

    /// Ids that have a session file and no live process.
    fn dead_ids(&self) -> BTreeSet<String> {
        // A failing probe leaves `alive` stale or dropped, so no session is known to be dead.
        if self.probe_failed() {
            return BTreeSet::new();
        }
        let live = self.live_ids();
        let ids = self.files.iter().map(|f| &f.session_id);
        ids.filter(|id| !live.contains(*id)).cloned().collect()
    }

    /// Remembers the transcript path a hook named for `id` when it lies under the projects
    /// directory. A path that does not exist yet drops the one held: the session has moved on
    /// to another transcript, and the derived ones find it once it is written.
    fn note_transcript_path(&mut self, id: &str, path: Option<&str>) {
        let Some(path) = path else {
            return;
        };
        let path = Path::new(path);
        if !path.is_absolute() {
            return;
        }
        // Symlinks are resolved so that no component can lead out of the projects directory.
        let Ok(real) = clean(path).canonicalize() else {
            self.hook_paths.remove(id);
            return;
        };
        let Ok(root) = self.paths.projects_dir().canonicalize() else {
            return;
        };
        if real.starts_with(root) {
            // Another spelling of the followed file is held as the reader spells it: the two
            // are compared as text, and a difference opens the reader anew.
            let followed = self.transcripts.get(id).map(TranscriptReader::path);
            let same = followed.filter(|p| *p != real && p.canonicalize().is_ok_and(|c| c == real));
            let held = same.map_or(real, Path::to_path_buf);
            self.hook_paths.insert(id.to_string(), held);
        }
    }

    /// The first existing transcript of `file`: the hook's, then the derived ones.
    fn transcript_path(&self, file: &SessionFile) -> Option<PathBuf> {
        if !valid_session_id(&file.session_id) {
            return None;
        }
        let derived =
            transcript_candidates(&self.paths.projects_dir(), &file.cwd, &file.session_id);
        self.hook_paths
            .get(&file.session_id)
            .cloned()
            .into_iter()
            .chain(derived)
            .find(|p| p.is_file())
    }

    /// Opens readers for new live sessions and for those a hook moved to another transcript,
    /// drops those of gone ones and puts the facts that changed into `out`.
    fn follow_transcripts(&mut self, now_ms: u64, out: &mut BTreeMap<String, TranscriptFacts>) {
        let live = self.live_ids();
        self.transcripts.retain(|id, _| live.contains(id));
        self.hook_paths.retain(|id, _| live.contains(id));
        let wanted: Vec<(String, PathBuf)> = self
            .live_files()
            .filter_map(|f| {
                let path = match self.transcripts.get(&f.session_id) {
                    None => self.transcript_path(f),
                    Some(reader) => self
                        .hook_paths
                        .get(&f.session_id)
                        .filter(|p| p.as_path() != reader.path() && p.is_file())
                        .cloned(),
                };
                Some((f.session_id.clone(), path?))
            })
            .collect();
        for (id, path) in wanted {
            let reader = TranscriptReader::open(path, TRANSCRIPT_REPLAY);
            if self.transcripts.insert(id.clone(), reader).is_some() {
                // The old file's facts go even if the new one says nothing yet.
                out.insert(id, TranscriptFacts::default());
            }
        }
        for (id, reader) in &mut self.transcripts {
            if reader.poll(now_ms) {
                out.insert(id.clone(), reader.facts().clone());
            }
        }
    }

    /// Runs the usage, hooks flag, point and prune jobs when due.
    fn run_slow(&mut self, now_ms: u64) {
        if due(self.slow_at, now_ms, SLOW_MS) {
            let _mark = mark(self.marks.as_ref(), Job::Slow);
            self.slow_at = Some(now_ms);
            self.usage = self.slow.usage(now_ms);
            self.hooks_installed = self.slow.hooks_installed();
            let (files, alive, transcripts) = (&self.files, &self.alive, &self.transcripts);
            let queries: Vec<PointQuery> = files
                .iter()
                .filter(|f| alive.contains(&f.pid))
                .map(|f| {
                    let facts = transcripts.get(&f.session_id).map(TranscriptReader::facts);
                    PointQuery {
                        id: &f.session_id,
                        cwd: &f.cwd,
                        model: facts.and_then(|t| t.model.as_deref()),
                        calibrated: facts.and_then(|t| t.auto_compact_pre_tokens),
                    }
                })
                .collect();
            self.points = self.slow.points(&queries, now_ms);
        }
        // While a probe is failing, `alive` is stale or dropped, and no answer says a session
        // is dead: every session whose file is still on disk keeps its events, however old.
        if due(self.prune_at, now_ms, PRUNE_MS) {
            let _mark = mark(self.marks.as_ref(), Job::Slow);
            self.prune_at = Some(now_ms);
            let keep = if self.probe_failures > 0 {
                self.files.iter().map(|f| f.session_id.clone()).collect()
            } else {
                self.live_ids()
            };
            self.slow.prune(&keep, now_ms);
        }
    }
}

#[cfg(test)]
mod tests;
