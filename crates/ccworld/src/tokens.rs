//! ccworld's own token history: totals per session per hour, then per local day, and the
//! ledger that makes each reply count once however often it is read (docs/decisions/0045).
//!
//! Pure model: no files, no clock, no JSON. The ledger knows transcript paths only as keys.
//!
//! Must not know: how transcripts are found or read, the file format, pixels.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub use crate::claude::transcript::marks::Starter;
pub use crate::claude::transcript::usage::{Compaction, Counts, Reply, StreamState};

mod fold;
pub use fold::{FOLD_LOOKUPS, OffsetAt, TryOffsetAt, day_start, local_day};
mod ids;
pub use ids::IdSet;
use ids::Union;
pub mod ingest;
pub mod range;
pub mod spend;
pub mod summary;
pub mod worker;

/// How long totals stay hourly, in seconds: 8 days, so a 7-day range is always whole.
pub const HOURLY_KEEP_S: u64 = 8 * 86_400;

/// Totals of one bucket.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// The four token kinds, subagents' included.
    pub counts: Counts,
    /// Requests found cold.
    pub cold: u64,
    /// Requests that could be judged cold or not: the share's denominator. A stream's first
    /// request and a top-up are not among them.
    pub counted: u64,
    /// The part of `counts.output` that subagents wrote.
    pub subagent_output: u64,
}

impl Tally {
    /// Adds `other` field by field.
    pub fn add(&mut self, other: &Tally) {
        add_counts(&mut self.counts, &other.counts);
        self.cold = self.cold.saturating_add(other.cold);
        self.counted = self.counted.saturating_add(other.counted);
        self.subagent_output = self.subagent_output.saturating_add(other.subagent_output);
    }
}

/// Adds `b` to `a` kind by kind.
pub fn add_counts(a: &mut Counts, b: &Counts) {
    a.input = a.input.saturating_add(b.input);
    a.cache_write = a.cache_write.saturating_add(b.cache_write);
    a.cache_read = a.cache_read.saturating_add(b.cache_read);
    a.output = a.output.saturating_add(b.output);
}

/// What a bucket holds beside its [`Tally`], counted only by versions that know it: a bucket
/// saved before has none, so a [`Detail`] says nothing about the time before it was kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Detail {
    /// Replies counted, each once; a top-up is not one.
    pub requests: u64,
    /// Compactions marked in the transcripts, each once.
    pub compactions: u64,
    /// The four kinds by the model the transcript names. What the bucket's [`Tally`] holds
    /// beyond their sum was counted before models were kept, or of a reply that named none.
    pub models: BTreeMap<String, Counts>,
    /// Where the requests went: helpers, context sizes and what started them.
    pub spend: spend::Spend,
    /// The cache-write tokens of the requests counted in [`Tally::cold`]. Kept only from the
    /// version that added it: nothing says what earlier hours held.
    pub cold_write: u64,
    /// The part of the tally's `input` that subagents used; kept as `cold_write` is.
    pub subagent_input: u64,
    /// The part of the tally's `cache_write` that subagents used; kept as `cold_write` is.
    pub subagent_cache_write: u64,
    /// The part of the tally's `cache_read` that subagents used; kept as `cold_write` is.
    pub subagent_cache_read: u64,
}

impl Detail {
    /// Adds `other` field by field, model by model.
    pub fn add(&mut self, other: &Detail) {
        self.requests = self.requests.saturating_add(other.requests);
        self.compactions = self.compactions.saturating_add(other.compactions);
        self.cold_write = self.cold_write.saturating_add(other.cold_write);
        self.subagent_input = self.subagent_input.saturating_add(other.subagent_input);
        self.subagent_cache_write = self
            .subagent_cache_write
            .saturating_add(other.subagent_cache_write);
        self.subagent_cache_read = self
            .subagent_cache_read
            .saturating_add(other.subagent_cache_read);
        for (model, counts) in &other.models {
            add_counts(self.models.entry(model.clone()).or_default(), counts);
        }
        self.spend.add(&other.spend);
    }

    /// The four kinds of every model it names, summed.
    pub fn known(&self) -> Counts {
        let mut sum = Counts::default();
        for counts in self.models.values() {
            add_counts(&mut sum, counts);
        }
        sum
    }
}

/// Who a session is; never a path or message text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Label {
    /// The name the user gave it, or empty.
    pub name: String,
    /// The last component of its working directory, or empty.
    pub folder: String,
    /// It is (or was) the keeper.
    pub keeper: bool,
}

impl Label {
    /// Takes `other`'s name and folder where they are not empty and its keeper mark, as
    /// [`History::label`] does. Whether anything changed.
    pub fn merge(&mut self, other: &Label) -> bool {
        let before = self.clone();
        self.keeper |= other.keeper;
        if !other.name.is_empty() {
            self.name.clone_from(&other.name);
        }
        if !other.folder.is_empty() {
            self.folder.clone_from(&other.folder);
        }
        *self != before
    }
}

/// Labels by session id: what the app knows of its live sessions, for the history to keep.
pub type Labels = BTreeMap<String, Label>;

/// What a session's first reply outside subagents was, as the history holds it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Start {
    /// No such reply has been counted yet.
    #[default]
    Unseen,
    /// Its input, cache write and cache read, summed: how large the session started.
    Known(u64),
    /// It was counted before this was kept, so it is not known, and no later reply stands in.
    Lost,
}

/// One session's history.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionHistory {
    /// Who it is.
    pub label: Label,
    /// Totals by the UTC start of their hour, in seconds since the epoch.
    pub hours: BTreeMap<u64, Tally>,
    /// Older totals by local date, as days since 1970-01-01.
    pub days: BTreeMap<i64, Tally>,
    /// The [`Detail`] of the hours, by the same keys as `hours`. A compaction with no reply in
    /// its hour has a detail and no tally.
    pub hour_detail: BTreeMap<u64, Detail>,
    /// The [`Detail`] of the days, by the same keys as `days`.
    pub day_detail: BTreeMap<i64, Detail>,
    /// The name of the git repository its working directory is in; empty when unknown.
    pub repo: String,
    /// How large the session started.
    pub start: Start,
    /// The hash of each file its `Read` calls read, at most [`spend::MAX_READ_FILES`]: what
    /// tells a repeated read. Never a path.
    pub read_files: BTreeSet<u64>,
}

/// All sessions' totals: what the table, the range query and the keeper's summary read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    /// By session id.
    pub sessions: BTreeMap<String, SessionHistory>,
    /// Every transcript there was at the first start has been read once.
    pub backfill_done: bool,
}

impl History {
    /// Adds `reply` to `session` in the hour of its time. A top-up adds its counts but is not
    /// a request.
    pub fn add(&mut self, session: &str, reply: &Reply) {
        let mut tally = Tally {
            counts: reply.counts,
            ..Tally::default()
        };
        if !reply.top_up && reply.cold.is_some() {
            tally.counted = 1;
            tally.cold = u64::from(reply.cold == Some(true));
        }
        if reply.subagent {
            tally.subagent_output = reply.counts.output;
        }
        let hour = reply.ts_ms / 1000 / 3600 * 3600;
        let held = self.session(session);
        held.hours.entry(hour).or_default().add(&tally);
        if held.start == Start::Unseen && !reply.subagent && !reply.top_up {
            let c = &reply.counts;
            let size = c.input.saturating_add(c.cache_write);
            held.start = Start::Known(size.saturating_add(c.cache_read));
        }
        let detail = held.hour_detail.entry(hour).or_default();
        if !reply.top_up {
            detail.requests = detail.requests.saturating_add(1);
        }
        if tally.cold > 0 {
            detail.cold_write = detail.cold_write.saturating_add(reply.counts.cache_write);
        }
        if reply.subagent {
            let c = &reply.counts;
            detail.subagent_input = detail.subagent_input.saturating_add(c.input);
            detail.subagent_cache_write = detail.subagent_cache_write.saturating_add(c.cache_write);
            detail.subagent_cache_read = detail.subagent_cache_read.saturating_add(c.cache_read);
        }
        if let Some(model) = &reply.model {
            add_counts(
                detail.models.entry(model.clone()).or_default(),
                &reply.counts,
            );
        }
    }

    /// Adds `compaction` to `session` in the hour of its time.
    pub fn add_compaction(&mut self, session: &str, compaction: &Compaction) {
        let hour = compaction.ts_ms / 1000 / 3600 * 3600;
        let detail = self.session(session).hour_detail.entry(hour).or_default();
        detail.compactions = detail.compactions.saturating_add(1);
    }

    /// Sets the repository name of `session`; an empty one leaves the name held.
    pub fn set_repo(&mut self, session: &str, repo: &str) {
        if !repo.is_empty() {
            repo.clone_into(&mut self.session(session).repo);
        }
    }

    /// Sets the name and folder of `session`. An empty name or folder leaves the one held, so
    /// that a folder learnt from a transcript never wipes a name the user gave. Once marked the
    /// keeper, it stays so.
    pub fn label(&mut self, session: &str, label: Label) {
        let held = &mut self.session(session).label;
        held.keeper |= label.keeper;
        if !label.name.is_empty() {
            held.name = label.name;
        }
        if !label.folder.is_empty() {
            held.folder = label.folder;
        }
    }

    /// A copy with each session's label, hours and days and no `hour_detail` or
    /// `day_detail`: what the screen reads. Only `tokens --json` reads the detail, and from the
    /// saved file, so copying it into every snapshot would cost for nothing.
    #[must_use]
    pub fn without_detail(&self) -> History {
        let sessions = self.sessions.iter().map(|(id, s)| {
            let kept = SessionHistory {
                label: s.label.clone(),
                hours: s.hours.clone(),
                days: s.days.clone(),
                ..SessionHistory::default()
            };
            (id.clone(), kept)
        });
        History {
            sessions: sessions.collect(),
            backfill_done: self.backfill_done,
        }
    }

    /// Gives each session the history holds the label `labels` has for it, as
    /// [`Label::merge`] does; a session with no totals yet is not added. Whether any changed.
    pub fn relabel(&mut self, labels: &Labels) -> bool {
        let mut changed = false;
        for (id, label) in labels {
            if let Some(held) = self.sessions.get_mut(id) {
                changed |= held.label.merge(label);
            }
        }
        changed
    }

    /// Marks `session` as the keeper.
    pub fn mark_keeper(&mut self, session: &str) {
        self.session(session).label.keeper = true;
    }

    fn session(&mut self, session: &str) -> &mut SessionHistory {
        self.sessions.entry(session.to_string()).or_default()
    }
}

/// Where reading one transcript file has got to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Position {
    /// The file's inode when last read: another one means the file was replaced.
    pub ino: u64,
    /// Its length when last read.
    pub len: u64,
    /// Its modification time when last read, in milliseconds since the epoch.
    pub mtime_ms: u64,
    /// The byte after the last whole line read: `Tail::committed_offset`.
    pub offset: u64,
    /// Which of its streams have had their first request.
    pub stream: StreamState,
    /// What started the requests that follow, in its own stream and in its inline sidechain:
    /// the kind of the latest prompt read in each.
    pub started: [Starter; 2],
    /// The session its replies count towards.
    pub session: String,
}

/// One transcript file's position and the replies it holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    /// Where reading has got to.
    pub at: Position,
    /// [`id_hash`] of every reply read from the file, counted here or elsewhere.
    pub ids: IdSet,
    /// The reply last read from this file, if it was counted: a top-up counts only after it.
    /// Not saved: a reader resumed part way has forgotten every reply, so the first thing it
    /// gives is never a top-up.
    pub last_counted: Option<u64>,
}

/// What makes counting exactly-once: a cursor per transcript file. A reply is counted the
/// first time any file shows it, and stays known while any file that showed it is listed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ledger {
    cursors: BTreeMap<PathBuf, Cursor>,
    /// Answers for the ids of every cursor together, so a lookup need not visit each. Every id
    /// put in a cursor goes through [`Ledger::note`], or the union would deny it.
    union: Union,
}

impl Ledger {
    /// A ledger of `cursors`, as loaded.
    pub fn from_cursors(cursors: BTreeMap<PathBuf, Cursor>) -> Ledger {
        let union = Union::of(id_sets(&cursors));
        Ledger { cursors, union }
    }

    /// Every cursor, by file.
    pub fn cursors(&self) -> &BTreeMap<PathBuf, Cursor> {
        &self.cursors
    }

    /// Where reading `file` has got to; a file not seen before starts at the default.
    pub fn position(&mut self, file: &Path) -> &mut Position {
        &mut self.cursor(file).at
    }

    /// Some file listed has shown the reply.
    pub fn seen(&self, id_hash: u64) -> bool {
        self.union.holds(id_hash, id_sets(&self.cursors))
    }

    /// Whether `reply`, just read from `file`, is to be counted. It is noted as held by
    /// `file` either way. A reply is new only if no file has shown it; a top-up counts only
    /// if the reply read from `file` just before it did.
    pub fn admit(&mut self, file: &Path, reply: &Reply) -> bool {
        let id = id_hash(&reply.id);
        if reply.top_up {
            return self.cursor(file).last_counted == Some(id);
        }
        self.note(file, id, true)
    }

    /// Whether the compaction known by `key`, just read from `file`, is to be counted: only if
    /// no file has shown it. It is noted as held by `file` either way, as a reply is, and
    /// leaves the reply a top-up may follow as it was.
    pub fn admit_compaction(&mut self, file: &Path, key: &str) -> bool {
        self.admit_key(file, key)
    }

    /// Whether the mark known by `key` (a tool call or result), just read from `file`, is to
    /// be counted, as [`Ledger::admit_compaction`] decides for a compaction.
    pub fn admit_key(&mut self, file: &Path, key: &str) -> bool {
        self.note(file, id_hash(key), false)
    }

    /// Drops the cursor, and so the ids, of every file not in `present`. `present` must list
    /// every transcript that exists: a file left out of a failed or partial scan loses its
    /// ids, and its replies are counted again when it is next read.
    pub fn forget_missing(&mut self, present: &BTreeSet<PathBuf>) {
        let before = self.cursors.len();
        self.cursors.retain(|file, _| present.contains(file));
        if self.cursors.len() != before {
            // Built again rather than counted down: files go rarely, and a filter cannot
            // give an id back.
            self.union = Union::of(id_sets(&self.cursors));
        }
    }

    /// Gives back what a long stretch of reading held to look ids up faster.
    pub fn rest(&mut self) {
        self.union.rest();
    }

    /// Puts `id` in `file`'s cursor; whether no file had shown it. Of a `reply`, which a
    /// top-up may follow, the cursor keeps whether it was counted.
    fn note(&mut self, file: &Path, id: u64, reply: bool) -> bool {
        // One walk to the cursor where no search is needed: comparing paths costs more than
        // everything else here.
        let mut cursor = self.cursors.entry(file.to_path_buf()).or_default();
        // The file itself is asked first: a transcript repeats an id on the lines after it.
        let held = cursor.ids.holds(id)
            || if let Some(held) = self.union.sure(id) {
                held
            } else {
                let found = self.union.find(id, id_sets(&self.cursors));
                cursor = self.cursors.entry(file.to_path_buf()).or_default();
                found
            };
        cursor.ids.insert(id);
        if reply {
            cursor.last_counted = (!held).then_some(id);
        }
        if !held {
            self.union.add(id, id_sets(&self.cursors));
        }
        !held
    }

    fn cursor(&mut self, file: &Path) -> &mut Cursor {
        self.cursors.entry(file.to_path_buf()).or_default()
    }
}

fn id_sets(cursors: &BTreeMap<PathBuf, Cursor>) -> impl Iterator<Item = &IdSet> + Clone {
    cursors.values().map(|c| &c.ids)
}

/// Counts `reply`, read from `file`, into `session` if [`Ledger::admit`] says so; whether it
/// did.
pub fn count(
    history: &mut History,
    ledger: &mut Ledger,
    file: &Path,
    session: &str,
    reply: &Reply,
) -> bool {
    let counted = ledger.admit(file, reply);
    if counted {
        history.add(session, reply);
    }
    counted
}

/// Counts `compaction`, read from `file`, into `session` if [`Ledger::admit_compaction`] says
/// so; whether it did.
pub fn count_compaction(
    history: &mut History,
    ledger: &mut Ledger,
    file: &Path,
    session: &str,
    compaction: &Compaction,
) -> bool {
    let counted = ledger.admit_compaction(file, &compaction.key);
    if counted {
        history.add_compaction(session, compaction);
    }
    counted
}

/// FNV-1a 64 of a message id or a compaction's key: all that is kept of it.
pub fn id_hash(id: &str) -> u64 {
    id.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[cfg(test)]
mod detail_tests;
#[cfg(test)]
mod fields_tests;
#[cfg(test)]
mod tests;
