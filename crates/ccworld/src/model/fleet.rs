//! The fleet: one tracker per live session, each poll's events routed to the right one, display
//! names, and the `FleetView` drawn from it each tick.
//!
//! Every per-session structure is bounded by the live sessions; events for an id whose file
//! has not appeared yet wait in a queue bounded by age, per-id length and id count (decision 9).
//! Custom names come in as a map and leave through `take_carried`; persisting them is the app's.
//!
//! Must not know: files, pixels, the terminal, the UI.

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_keeper;
#[cfg(test)]
mod tests_view;
#[cfg(test)]
mod tests_visit;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::claude::sessions::SessionFile;
use crate::claude::transcript::{TranscriptFacts, WINDOW_MS, output_since, tokens_per_sec};
use crate::events::EventLine;
use crate::model::cap::hidden_ids;
use crate::model::machine::{Step, Tracker};
use crate::model::names::{NameInput, base_name, display_names};
use crate::model::types::{
    CacheClock, Compaction, Context, FleetView, PlanLimit, Session, Snapshot, Transition, Usage,
};
use crate::text;
use crate::tokens::History;

pub use crate::model::cap::MAX_SHIPS;
/// What the keeper's session is called wherever it is named: by the lighthouse, in its panel
/// and in a notice.
pub const KEEPER_NAME: &str = "keeper";
/// How long events for an unknown id wait for its file, in milliseconds.
pub const PENDING_MS: u64 = 600_000;
/// The most events kept waiting for one unknown id; the oldest go first.
pub const PENDING_PER_ID: usize = 200;
/// The most unknown ids with waiting events; the one quiet longest goes first.
pub const PENDING_IDS: usize = 256;
/// A replayed `Done` older than this before ccworld started is settled to `Anchored`, so a
/// restart does not light every idle session (owner default, R4 MINOR 11). A `Done` is judged
/// once, in the poll that reaches it, against the earlier of the start and that poll's clock.
pub const REPLAY_DONE_CUTOFF_MS: u64 = 1_800_000;

/// Every live session's state, advanced by [`Fleet::update`] once per poll.
#[derive(Debug, Default)]
pub struct Fleet {
    /// One per live session id.
    trackers: BTreeMap<String, Tracker>,
    /// The live sessions' files, by session id.
    files: BTreeMap<String, SessionFile>,
    /// The last transcript facts per live session; a snapshot carries only changed ones.
    facts: BTreeMap<String, TranscriptFacts>,
    /// The last compaction point per live session.
    points: BTreeMap<String, u64>,
    /// The newest token history, for the shares of usage.
    history: Option<Arc<History>>,
    /// Events for ids with no session file yet, oldest first.
    pending: BTreeMap<String, VecDeque<EventLine>>,
    /// For a live pid whose session id changed, the id it had before: `/clear` and `/resume`
    /// keep the process and its file but start a new id.
    previous: BTreeMap<u32, String>,
    /// Renames made in ccworld, by session id.
    custom: BTreeMap<String, String>,
    /// Renames moved to a new id since the last `take_carried`.
    carried: Vec<(String, String)>,
    /// Ids a process took over from its old one since the last `take_restarted`.
    restarted: Vec<(String, String)>,
    usage: Option<Usage>,
    plan_limit: Option<PlanLimit>,
    hooks: bool,
    started_ms: u64,
    /// The pid of the keeper's session, as the last poll said.
    keeper: Option<u32>,
    /// Whether the last poll said the user started that session outside ccworld.
    adopted: bool,
}

impl Fleet {
    /// An empty fleet with the persisted renames and ccworld's start time.
    #[must_use]
    pub fn new(custom: BTreeMap<String, String>, started_ms: u64) -> Fleet {
        Fleet {
            custom,
            started_ms,
            ..Fleet::default()
        }
    }

    /// Applies one poll: keeps only sessions whose pid is alive, steps each with its events
    /// (waiting ones first for a new session) and its last transcript facts, visits those whose
    /// pid was focused, and returns the transitions ordered by when they happened.
    pub fn update(&mut self, snap: &Snapshot) -> Vec<Transition> {
        let now = snap.now_ms;
        self.refresh_files(snap);
        for (id, facts) in &snap.transcripts {
            if self.files.contains_key(id) {
                self.facts.insert(id.clone(), facts.clone());
            }
        }
        for (id, point) in &snap.points {
            if self.files.contains_key(id) {
                self.points.insert(id.clone(), *point);
            }
        }
        let known: BTreeSet<&str> = snap
            .sessions
            .iter()
            .map(|f| f.session_id.as_str())
            .collect();
        let mut by_id: BTreeMap<&str, Vec<EventLine>> = BTreeMap::new();
        for ev in &snap.events {
            by_id.entry(&ev.session_id).or_default().push(ev.clone());
        }
        for (id, evs) in &by_id {
            if !known.contains(id) {
                self.queue(id, evs);
            }
        }
        self.prune_pending(now, &known);
        // After the wall clock stepped back, a turn that ends now is stamped before the start:
        // it is live, not replayed, so the cutoff never lies more than 30 minutes before now.
        let cutoff = self
            .started_ms
            .min(now)
            .saturating_sub(REPLAY_DONE_CUTOFF_MS);
        let mut out = Vec::new();
        let ids: Vec<(String, u32)> = self
            .files
            .iter()
            .map(|(id, f)| (id.clone(), f.pid))
            .collect();
        for (id, pid) in ids {
            let mut evs: Vec<EventLine> = Vec::new();
            if !self.trackers.contains_key(&id) {
                evs.extend(self.pending.remove(&id).unwrap_or_default());
            }
            evs.extend(by_id.remove(id.as_str()).unwrap_or_default());
            self.carry(&id, pid, &evs);
            let Some(file) = self.files.get(&id) else {
                continue;
            };
            let tracker = self
                .trackers
                .entry(id.clone())
                .or_insert_with(|| Tracker::new(file, now));
            let before = tracker.activity().clone();
            let step = Step {
                now_ms: now,
                file,
                events: &evs,
                transcript: self.facts.get(&id),
            };
            out.extend(tracker.step(&step));
            if snap.focused.contains(&pid) {
                tracker.visit(now);
            }
            // Judged only when reached: a later poll's cutoff, once the clock moved forward
            // again, must not settle a turn that ended live.
            if tracker.activity() != &before {
                tracker.settle_replayed(cutoff);
            }
        }
        self.refresh_plan_limit(now);
        self.usage.clone_from(&snap.usage);
        self.hooks = snap.hooks_installed;
        self.keeper = snap.keeper;
        self.adopted = snap.adopted;
        out.sort_by_key(Transition::since_ms);
        out
    }

    /// Takes the newest token history: once it has read every transcript, the shares of usage
    /// are taken from it.
    pub fn take_history(&mut self, history: Arc<History>) {
        self.history = Some(history);
    }

    /// The fleet at `now_ms`: every live ship by start time. The ones beyond [`MAX_SHIPS`] are
    /// named in `hidden` (see [`hidden_ids`]): they are not drawn but stay in `ships`, so Tab,
    /// the panel and the notices still reach them. The keeper's session is not a ship: it is
    /// `keeper`, and is not counted in `total`; its output still counts in every share.
    #[must_use]
    pub fn view(&self, now_ms: u64) -> FleetView {
        let names = self.names();
        let live = self.files.keys();
        let total_out: u64 = live.map(|id| self.share_output(id, now_ms)).sum();
        let (keeper, ships): (Vec<Session>, Vec<Session>) = self
            .live_ids()
            .iter()
            .filter_map(|id| self.session(id, &names, now_ms, total_out))
            .partition(|s| Some(s.pid) == self.keeper);
        FleetView {
            hidden: hidden_ids(&ships),
            total: self.files.values().filter(|f| !self.is_keeper(f)).count(),
            ships,
            keeper: keeper.into_iter().next().map(|s| Session {
                name: KEEPER_NAME.to_owned(),
                ..s
            }),
            keeper_adopted: self.adopted,
            usage: self.usage.clone(),
            plan_limit: self.plan_limit.clone(),
            hooks_installed: self.hooks,
        }
    }

    /// The person looked at session `id`: a `Done` becomes `Anchored`.
    pub fn visit(&mut self, id: &str, now_ms: u64) {
        if let Some(t) = self.trackers.get_mut(id) {
            t.visit(now_ms);
        }
    }

    /// Sets the ccworld rename of `id`, or removes it with `None`.
    pub fn set_custom(&mut self, id: &str, name: Option<String>) {
        match name {
            Some(n) => self.custom.insert(id.to_owned(), n),
            None => self.custom.remove(id),
        };
    }

    /// The renames `/clear` or `/resume` moved since the last call, as (old id, new id), oldest
    /// first; the caller persists them.
    pub fn take_carried(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.carried)
    }

    /// The session ids a live process replaced (`/clear`, `/resume`) since the last call, as
    /// (old id, new id), oldest first; the caller moves what it holds for the old id.
    pub fn take_restarted(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.restarted)
    }

    /// The pid of live session `id`.
    #[must_use]
    pub fn pid_of(&self, id: &str) -> Option<u32> {
        self.files.get(id).map(|f| f.pid)
    }

    /// The live session running in process `pid`.
    #[must_use]
    pub fn id_of(&self, pid: u32) -> Option<String> {
        self.files
            .iter()
            .find(|(_, f)| f.pid == pid)
            .map(|(id, _)| id.clone())
    }

    /// The display name of live session `id`.
    #[must_use]
    pub fn name_of(&self, id: &str) -> Option<String> {
        self.names().remove(id)
    }

    /// The name the rename editor starts from for live session `id`: its rename, else Claude's
    /// name, else its folder, before clashes are told apart and before any cut for the screen.
    #[must_use]
    pub fn edit_name_of(&self, id: &str) -> Option<String> {
        let (id, f) = self.files.get_key_value(id)?;
        Some(base_name(&self.name_input(id, f, &display_cwd(f))))
    }

    /// How many unknown ids have events waiting for a session file, for the soak test.
    #[must_use]
    pub fn pending_ids(&self) -> usize {
        self.pending.len()
    }

    /// The live session ids in start order; a file without a start time sorts last.
    #[must_use]
    pub fn live_ids(&self) -> Vec<String> {
        let mut files: Vec<&SessionFile> = self.files.values().collect();
        files.sort_by_key(|f| (f.started_at_ms.unwrap_or(u64::MAX), &f.session_id));
        files.into_iter().map(|f| f.session_id.clone()).collect()
    }

    /// Keeps the files whose pid is alive, the last per id, and drops whatever belongs to
    /// sessions no longer live.
    fn refresh_files(&mut self, snap: &Snapshot) {
        let old: BTreeMap<u32, String> = self
            .files
            .values()
            .map(|f| (f.pid, f.session_id.clone()))
            .collect();
        self.files = snap
            .sessions
            .iter()
            .filter(|f| snap.alive.contains(&f.pid))
            .map(|f| (f.session_id.clone(), f.clone()))
            .collect();
        for f in self.files.values() {
            if let Some(was) = old.get(&f.pid).filter(|was| **was != f.session_id) {
                self.previous.insert(f.pid, was.clone());
                self.restarted.push((was.clone(), f.session_id.clone()));
            }
        }
        let live = &self.files;
        let pids: BTreeSet<u32> = live.values().map(|f| f.pid).collect();
        self.trackers.retain(|id, _| live.contains_key(id));
        self.facts.retain(|id, _| live.contains_key(id));
        self.points.retain(|id, _| live.contains_key(id));
        self.previous.retain(|pid, _| pids.contains(pid));
    }

    /// Holds events for `id`, which has no session file yet, keeping the newest.
    fn queue(&mut self, id: &str, evs: &[EventLine]) {
        let q = self.pending.entry(id.to_owned()).or_default();
        q.extend(evs.iter().cloned());
        while q.len() > PENDING_PER_ID {
            q.pop_front();
        }
    }

    /// Drops waiting events that are too old or whose session has a file but is not alive,
    /// then the ids quiet longest beyond [`PENDING_IDS`].
    fn prune_pending(&mut self, now_ms: u64, known: &BTreeSet<&str>) {
        let live = &self.files;
        self.pending
            .retain(|id, _| !known.contains(id.as_str()) || live.contains_key(id));
        for q in self.pending.values_mut() {
            q.retain(|e| now_ms.saturating_sub(e.ts_ms) < PENDING_MS);
        }
        self.pending.retain(|_, q| !q.is_empty());
        while self.pending.len() > PENDING_IDS {
            let quietest = self
                .pending
                .iter()
                .min_by_key(|(_, q)| q.back().map(|e| e.ts_ms))
                .map(|(id, _)| id.clone());
            if let Some(id) = quietest {
                self.pending.remove(&id);
            }
        }
    }

    /// R4 MINOR 24: a session start from `/clear` or `/resume` moves the rename of the id the
    /// same process had before to the new id, unless the new id has one already.
    fn carry(&mut self, id: &str, pid: u32, evs: &[EventLine]) {
        let restarted = evs.iter().any(|e| {
            e.event == "SessionStart" && matches!(e.source.as_deref(), Some("clear" | "resume"))
        });
        let Some(old) = self.previous.get(&pid).filter(|old| *old != id) else {
            return;
        };
        if !restarted || self.custom.contains_key(id) {
            return;
        }
        if let Some(name) = self.custom.remove(old) {
            self.custom.insert(id.to_owned(), name);
            self.carried.push((old.clone(), id.to_owned()));
        }
    }

    /// The plan limit in force: the latest reset any session reported, kept after that
    /// session ends, until the reset passes.
    fn refresh_plan_limit(&mut self, now_ms: u64) {
        for limit in self.trackers.values().filter_map(Tracker::plan_limit) {
            if self
                .plan_limit
                .as_ref()
                .is_none_or(|p| limit.resets_at_s > p.resets_at_s)
            {
                self.plan_limit = Some(limit.clone());
            }
        }
        if self
            .plan_limit
            .as_ref()
            .is_some_and(|p| now_ms >= p.resets_at_s.saturating_mul(1000))
        {
            self.plan_limit = None;
        }
    }

    /// What the naming rules need to know about live session `id`, whose file is `f` and whose
    /// working directory cleaned for display is `cwd`.
    fn name_input<'a>(&'a self, id: &'a str, f: &'a SessionFile, cwd: &'a Path) -> NameInput<'a> {
        NameInput {
            id,
            cwd,
            claude_name: f.name.as_deref(),
            name_source: f.name_source.as_deref(),
            branch: self.facts.get(id).and_then(|x| x.branch.as_deref()),
            custom: self.custom.get(id).map(String::as_str),
            started_ms: f.started_at_ms.unwrap_or(u64::MAX),
        }
    }

    /// Whether `file` is the keeper's session.
    fn is_keeper(&self, file: &SessionFile) -> bool {
        Some(file.pid) == self.keeper
    }

    /// Display names of the live sessions but the keeper's, by id: a ship is not told apart
    /// from a session that is not drawn as one.
    fn names(&self) -> BTreeMap<String, String> {
        let ships = || self.files.iter().filter(|(_, f)| !self.is_keeper(f));
        let cwds: BTreeMap<&String, PathBuf> =
            ships().map(|(id, f)| (id, display_cwd(f))).collect();
        let inputs: Vec<NameInput> = ships()
            .map(|(id, f)| self.name_input(id, f, &cwds[id]))
            .collect();
        display_names(&inputs)
    }

    /// The output of session `id` that its share of usage counts at `now_ms`. From the token
    /// history, subagents included, by whole hours from the one five hours ago; its own replies
    /// of the last five hours while there is no history that has read every transcript.
    fn share_output(&self, id: &str, now_ms: u64) -> u64 {
        let since = now_ms.saturating_sub(WINDOW_MS);
        let Some(history) = self.history.as_deref().filter(|h| h.backfill_done) else {
            return self.facts.get(id).map_or(0, |f| output_since(f, since));
        };
        let first_hour = since / 1000 / 3600 * 3600;
        history.sessions.get(id).map_or(0, |session| {
            let hours = session.hours.range(first_hour..);
            hours.map(|(_, tally)| tally.counts.output).sum()
        })
    }

    /// Session `id` as the UI sees it; `total_out` is all live sessions' output in the window.
    fn session(
        &self,
        id: &str,
        names: &BTreeMap<String, String>,
        now_ms: u64,
        total_out: u64,
    ) -> Option<Session> {
        let file = self.files.get(id)?;
        let tracker = self.trackers.get(id)?;
        let facts = self.facts.get(id);
        let share = facts.filter(|_| total_out > 0).map(|_| {
            let mine = u128::from(self.share_output(id, now_ms));
            u32::try_from(mine * 100 / u128::from(total_out)).unwrap_or(100)
        });
        Some(Session {
            id: id.to_owned(),
            pid: file.pid,
            cwd: display_cwd(file),
            name: names.get(id).cloned().unwrap_or_default(),
            activity: tracker.activity().clone(),
            model: facts.and_then(|f| f.model.clone()),
            branch: facts.and_then(|f| f.branch.clone()),
            context: facts.and_then(|f| f.context_tokens).map(|used| Context {
                used_tokens: used,
                point_tokens: self.points.get(id).copied(),
            }),
            tokens_per_sec: facts.map_or(0, |f| tokens_per_sec(f, now_ms)),
            subagents: tracker.subagents(),
            turn_started_ms: tracker.turn_started_ms(),
            doing: tracker.doing().map(str::to_owned),
            usage_share_pct: share,
            hooks_seen: tracker.saw_hooks(),
            compaction: facts
                .and_then(|f| f.last_compact)
                .map(|(at_ms, pre_tokens)| Compaction { at_ms, pre_tokens }),
            cache: facts.and_then(cache_clock),
        })
    }
}

/// When the session's prompt cache goes cold: from its last main request and the cache's
/// last known life; `None` while either is unknown.
fn cache_clock(f: &TranscriptFacts) -> Option<CacheClock> {
    let last = f.last_request?;
    Some(CacheClock {
        sent_ms: last.sent_ms,
        lifetime_ms: f.cache_life_ms?,
        tokens: last.tokens,
    })
}

/// The session's working directory as it may be stored and drawn (R22).
fn display_cwd(file: &SessionFile) -> PathBuf {
    PathBuf::from(text::clean(&file.cwd.to_string_lossy()))
}
