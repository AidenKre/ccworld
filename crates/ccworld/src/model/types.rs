//! The model's data: `Session`, `Activity`, `Zone`, `FleetView`, `Transition`, `Snapshot`.
//!
//! Must not know: files, pixels, the terminal, the UI.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

pub use crate::claude::statusline_input::{Usage, UsageWindow};

use crate::claude::sessions::SessionFile;
use crate::claude::transcript::TranscriptFacts;
use crate::events::EventLine;

/// Why a session is waiting for the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockReason {
    /// Waiting for permission to run the named tool.
    Permission {
        /// Name of the tool that needs permission.
        tool: String,
    },
    /// Waiting for an answer to a question.
    Question,
    /// Waiting for approval of a plan.
    Plan,
    /// Waiting on the person for a reason the session file does not give: only its `waiting`
    /// status says so.
    Waiting,
}

/// What a session is doing now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Activity {
    /// Running a turn.
    Working,
    /// Waiting for the person.
    Blocked {
        /// What it waits for.
        reason: BlockReason,
        /// When the wait began, in milliseconds since the epoch.
        since_ms: u64,
    },
    /// Finished a turn; the person has not looked yet.
    Done {
        /// When the turn ended, in milliseconds since the epoch.
        since_ms: u64,
    },
    /// Idle and already seen.
    Anchored {
        /// When it became idle, in milliseconds since the epoch.
        since_ms: u64,
    },
    /// Stopped mid-work by a plan limit that has since lifted, and neither gone on nor been
    /// looked at.
    CutOff {
        /// When the limit lifted, in milliseconds since the epoch.
        since_ms: u64,
    },
    /// Stopped by a plan limit; not an attention case.
    Limited {
        /// When the limit lifts, in seconds since the epoch.
        resets_at_s: u64,
        /// When the limit was hit, in milliseconds since the epoch.
        since_ms: u64,
    },
    /// The turn ended and background work it started still runs (decision 0198).
    Background {
        /// When the turn ended, in milliseconds since the epoch.
        since_ms: u64,
        /// Background agents running: the session goes on by itself when they finish.
        agents: u32,
        /// Other background tasks running: shells, monitors, servers.
        tasks: u32,
        /// The person has looked at the session since; only said once no agent runs.
        seen: bool,
    },
    /// The last request failed.
    Error {
        /// Short cleaned text of the failure.
        message: String,
        /// When it failed, in milliseconds since the epoch.
        since_ms: u64,
    },
}

/// Where a ship lies on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Zone {
    /// Working at sea.
    Fishing,
    /// At rest in the anchorage.
    Anchorage,
    /// Waiting at the pier.
    Pier,
}

impl Activity {
    /// The zone this activity puts a ship in; `None` for `Error`, which keeps the zone it had.
    #[must_use]
    pub fn zone(&self) -> Option<Zone> {
        match self {
            Activity::Working | Activity::Background { .. } => Some(Zone::Fishing),
            Activity::Blocked { .. } => Some(Zone::Pier),
            Activity::Done { .. }
            | Activity::Anchored { .. }
            | Activity::CutOff { .. }
            | Activity::Limited { .. } => Some(Zone::Anchorage),
            Activity::Error { .. } => None,
        }
    }

    /// True for the states that ask the person to act: `Blocked`, `Error`, `Done`, `CutOff`,
    /// and a `Background` with no agent left that has not been looked at.
    #[must_use]
    pub fn needs_attention(&self) -> bool {
        matches!(
            self,
            Activity::Blocked { .. }
                | Activity::Error { .. }
                | Activity::Done { .. }
                | Activity::CutOff { .. }
                | Activity::Background {
                    agents: 0,
                    seen: false,
                    ..
                }
        )
    }

    /// When the state began, in milliseconds; `None` for `Working`.
    #[must_use]
    pub fn since_ms(&self) -> Option<u64> {
        match self {
            Activity::Working => None,
            Activity::Blocked { since_ms, .. }
            | Activity::Done { since_ms }
            | Activity::Anchored { since_ms }
            | Activity::Background { since_ms, .. }
            | Activity::CutOff { since_ms }
            | Activity::Limited { since_ms, .. }
            | Activity::Error { since_ms, .. } => Some(*since_ms),
        }
    }
}

/// How full a session's context is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    /// Tokens in the context now.
    pub used_tokens: u64,
    /// Token count at which Claude Code compacts; unknown when `None`.
    pub point_tokens: Option<u64>,
}

impl Context {
    /// Used share of the compaction point in whole percent, saturating; `None` when the point
    /// is unknown or zero. May exceed 100.
    #[must_use]
    pub fn percent(&self) -> Option<u32> {
        let point = self.point_tokens.filter(|p| *p > 0)?;
        let pct = u128::from(self.used_tokens) * 100 / u128::from(point);
        Some(u32::try_from(pct).unwrap_or(u32::MAX))
    }
}

/// The latest compaction of a session's transcript.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Compaction {
    /// When it happened, in milliseconds.
    pub at_ms: u64,
    /// Tokens in the context just before, when the transcript says.
    pub pre_tokens: Option<u64>,
}

/// When a session's prompt cache goes cold, as of its last main-thread request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CacheClock {
    /// When that request was sent, in milliseconds since the epoch.
    pub sent_ms: u64,
    /// How long the cache lives after a request, in milliseconds, as the transcript says.
    pub lifetime_ms: u64,
    /// The tokens the request sent: input, cache write and cache read together.
    pub tokens: u64,
}

/// How long a working session shows no sign of life before it is quiet, in milliseconds.
pub const QUIET_AFTER_MS: u64 = 600_000;

/// One Claude Code session as the rest of the app sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// Claude's session id.
    pub id: String,
    /// Process id of the session.
    pub pid: u32,
    /// Working directory.
    pub cwd: PathBuf,
    /// Display name.
    pub name: String,
    /// Current activity.
    pub activity: Activity,
    /// Model name, when known.
    pub model: Option<String>,
    /// Git branch, when known.
    pub branch: Option<String>,
    /// Context fill, when known.
    pub context: Option<Context>,
    /// Output tokens, its subagents' among them, in the last 60 seconds: tokens per minute.
    pub tokens_per_min: u32,
    /// Running subagents.
    pub subagents: u32,
    /// Start of the current turn in milliseconds, while one runs.
    pub turn_started_ms: Option<u64>,
    /// Short text of what it is doing.
    pub doing: Option<String>,
    /// Share of the plan usage this session accounts for, in percent.
    pub usage_share_pct: Option<u32>,
    /// True once a hook event has been seen for it.
    pub hooks_seen: bool,
    /// Its latest compaction, if the transcript shows one.
    pub compaction: Option<Compaction>,
    /// When its prompt cache goes cold; `None` when the transcript does not say.
    pub cache: Option<CacheClock>,
    /// Its last sign of life, in milliseconds since the epoch: the newest hook event, line of
    /// its transcript or write to a subagent's.
    pub sign_ms: Option<u64>,
}

impl Session {
    /// How long, at `now_ms`, a working session has been without a sign of life, once that is
    /// [`QUIET_AFTER_MS`] or more; `None` in every other state. A session with no sign, or
    /// only one older than its turn, counts from the start of the turn. A time after `now_ms`
    /// counts as now.
    #[must_use]
    pub fn quiet_ms(&self, now_ms: u64) -> Option<u64> {
        if self.activity != Activity::Working {
            return None;
        }
        let since = self.sign_ms.max(self.turn_started_ms)?;
        Some(now_ms.saturating_sub(since)).filter(|age| *age >= QUIET_AFTER_MS)
    }
}

/// Another live session edited a file this one edited too, both of late.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clash {
    /// The other session's id.
    pub other: String,
    /// The file's name.
    pub file: String,
    /// When the other session edited it, in milliseconds since the epoch.
    pub at_ms: u64,
    /// When the clash is over, in milliseconds since the epoch.
    pub until_ms: u64,
    /// The two edits were in two worktrees of one repository, not to one file.
    pub weak: bool,
    /// The number of the tangle it belongs to: every session that a chain of clashes joins to
    /// this one has the same, and no other session has it. It stays while the tangle does.
    pub tangle: u32,
}

/// A plan limit that has been hit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanLimit {
    /// Name of the window that ran out.
    pub window: String,
    /// When it resets, in seconds since the epoch.
    pub resets_at_s: u64,
    /// When it was first hit, in milliseconds since the epoch.
    pub hit_ms: u64,
}

/// What the UI draws: the fleet at one instant.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct FleetView {
    /// Every live ship, in display order.
    pub ships: Vec<Session>,
    /// Ids of the ships past the cap of twelve (R35): in `ships` but not drawn, and counted in
    /// the top bar as `+N`.
    pub hidden: BTreeSet<String>,
    /// All live sessions but the keeper's.
    pub total: usize,
    /// The keeper's session while it runs: the lighthouse stands for it, so it is not in
    /// `ships` (docs/decisions/0043).
    pub keeper: Option<Session>,
    /// Whether `keeper` is a session the user started and named in the settings file, rather
    /// than one ccworld launched (docs/decisions/0060).
    pub keeper_adopted: bool,
    /// Plan usage, when known.
    pub usage: Option<Usage>,
    /// A plan limit in force, when any.
    pub plan_limit: Option<PlanLimit>,
    /// True when ccworld's hooks are installed.
    pub hooks_installed: bool,
    /// The clash each session's panel names, by session id.
    pub clashes: BTreeMap<String, Clash>,
    /// The size of the turn each finished session ended, by session id, where it is known.
    pub turns: BTreeMap<String, TurnSize>,
}

/// How big a finished turn was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurnSize {
    /// From the prompt to the end of the turn, in milliseconds.
    pub took_ms: u64,
    /// The different files its editing tools changed; 0 when none is known of, which is not
    /// the same as none changed.
    pub files: u32,
    /// Whether `files` is only the least there can have been.
    pub more: bool,
}

impl FleetView {
    /// Every live session: the ships, then the keeper's.
    pub fn sessions(&self) -> impl Iterator<Item = &Session> {
        self.ships.iter().chain(&self.keeper)
    }

    /// The live session `id`, a ship or the keeper's.
    #[must_use]
    pub fn session(&self, id: &str) -> Option<&Session> {
        self.sessions().find(|s| s.id == id)
    }
}

/// A change worth telling the person about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Transition {
    /// A session became blocked.
    Blocked {
        /// Session id.
        id: String,
        /// What it waits for.
        reason: BlockReason,
        /// When, in milliseconds.
        since_ms: u64,
    },
    /// A session hit an error.
    Errored {
        /// Session id.
        id: String,
        /// Short cleaned text of the failure.
        message: String,
        /// When, in milliseconds.
        since_ms: u64,
    },
    /// A plan limit was hit.
    PlanLimitHit {
        /// The limit.
        limit: PlanLimit,
        /// When, in milliseconds.
        since_ms: u64,
    },
}

impl Transition {
    /// When the transition happened, in milliseconds.
    #[must_use]
    pub fn since_ms(&self) -> u64 {
        match self {
            Transition::Blocked { since_ms, .. }
            | Transition::Errored { since_ms, .. }
            | Transition::PlanLimitHit { since_ms, .. } => *since_ms,
        }
    }
}

/// Everything read from outside in one poll.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Snapshot {
    /// Poll time in milliseconds since the epoch.
    pub now_ms: u64,
    /// The session files whose process is alive.
    pub sessions: Vec<SessionFile>,
    /// New event lines, ordered by (ts, seq).
    pub events: Vec<EventLine>,
    /// Transcript facts by session id; only those that changed this poll.
    pub transcripts: BTreeMap<String, TranscriptFacts>,
    /// Ids with a session file but no live process, and no live file under the same id. Empty
    /// while the process probe is failing: it then says nothing about who is dead.
    pub dead: BTreeSet<String>,
    /// Plan usage, when known.
    pub usage: Option<Usage>,
    /// True when ccworld's hooks are installed.
    pub hooks_installed: bool,
    /// Compaction points in tokens by session id.
    pub points: BTreeMap<String, u64>,
    /// Pids the terminal reported focused since the last update.
    pub focused: BTreeSet<u32>,
    /// The pid of the keeper's session, when one of `sessions` is the keeper.
    pub keeper: Option<u32>,
    /// Whether that keeper is a session the user started outside ccworld and named in the
    /// settings file, rather than one ccworld launched.
    pub adopted: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Activity> {
        vec![
            Activity::Working,
            Activity::Blocked {
                reason: BlockReason::Question,
                since_ms: 1,
            },
            Activity::Done { since_ms: 2 },
            Activity::Anchored { since_ms: 3 },
            Activity::Limited {
                resets_at_s: 9,
                since_ms: 4,
            },
            Activity::Error {
                message: "x".into(),
                since_ms: 5,
            },
        ]
    }

    #[test]
    fn zones_follow_the_state() {
        let zones: Vec<_> = all().iter().map(Activity::zone).collect();
        assert_eq!(
            zones,
            [
                Some(Zone::Fishing),
                Some(Zone::Pier),
                Some(Zone::Anchorage),
                Some(Zone::Anchorage),
                Some(Zone::Anchorage),
                None
            ]
        );
    }

    #[test]
    fn attention_is_blocked_error_done_only() {
        let flags: Vec<_> = all().iter().map(Activity::needs_attention).collect();
        assert_eq!(flags, [false, true, true, false, false, true]);
    }

    #[test]
    fn since_ms_per_variant() {
        let since: Vec<_> = all().iter().map(Activity::since_ms).collect();
        assert_eq!(since, [None, Some(1), Some(2), Some(3), Some(4), Some(5)]);
    }

    #[test]
    fn percent_rounds_down_and_allows_over_100() {
        let c = |used, point| Context {
            used_tokens: used,
            point_tokens: point,
        };
        assert_eq!(c(41_000, Some(100_000)).percent(), Some(41));
        assert_eq!(c(150_000, Some(100_000)).percent(), Some(150));
        assert_eq!(c(1, None).percent(), None);
        assert_eq!(c(1, Some(0)).percent(), None);
        assert_eq!(c(u64::MAX, Some(1)).percent(), Some(u32::MAX));
        assert_eq!(c(u64::MAX, Some(u64::MAX)).percent(), Some(100));
    }

    #[test]
    fn zones_order_fishing_before_pier() {
        assert!(Zone::Fishing < Zone::Anchorage && Zone::Anchorage < Zone::Pier);
    }

    #[test]
    fn defaults_are_empty() {
        assert_eq!(FleetView::default().total, 0);
        assert_eq!(Usage::default().five_hour, None);
        assert_eq!(Snapshot::default().sessions.len(), 0);
    }
}
