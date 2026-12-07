//! Notice decisions: which transitions become a notification, and when.
//!
//! Must not know: files, pixels, the terminal, the UI.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::types::{BlockReason, FleetView, PlanLimit, Transition};

/// What a notice is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    /// A session is waiting for the person.
    Blocked(BlockReason),
    /// A session hit an error; carries the cleaned failure text.
    Errored(String),
    /// A plan limit was hit.
    PlanLimit(PlanLimit),
}

/// One notification to send, without its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// Notification id, `ccw-<start>-<n>`: the run's start time in milliseconds, then n
    /// counting from 1. The start time stops a click on an earlier run's notification
    /// from matching this run's.
    pub id: String,
    /// What happened.
    pub kind: NoticeKind,
    /// Session it is about; none for a plan limit.
    pub session_id: Option<String>,
    /// Process id of that session, from the view.
    pub pid: Option<u32>,
    /// When it happened, in milliseconds since the epoch.
    pub since_ms: u64,
}

/// Most "already sent" keys kept for sessions that are gone.
pub const KEEP_KEYS: usize = 256;
/// Most "already sent" keys kept for each live session. One, because the soak test and hunt
/// rule 7 bound the keys by `live + KEEP_KEYS + 2`, and the machine emits each transition once,
/// so the newest key is the only one a repeat could still match.
pub const KEEP_LIVE_KEYS: usize = 1;
/// Most click targets remembered.
pub const KEEP_TARGETS: usize = 64;

/// Remembers what was sent so nothing is sent twice.
pub struct Notifier {
    /// Transitions older than this are replay and never notify.
    started_ms: u64,
    /// Keys already sent.
    sent: BTreeSet<String>,
    /// The same keys, oldest first.
    order: VecDeque<String>,
    /// Click targets, oldest first: notice id, session id, pid.
    targets: VecDeque<(String, String, u32)>,
    /// Number of the next notice.
    next: u64,
}

impl Notifier {
    /// A notifier that ignores everything that began before `started_ms`.
    pub fn new(started_ms: u64) -> Notifier {
        Notifier {
            started_ms,
            sent: BTreeSet::new(),
            order: VecDeque::new(),
            targets: VecDeque::new(),
            next: 1,
        }
    }

    /// Notices for the transitions not seen before. A notice later dropped for
    /// focus still counts as sent. A transition is not repeated while its key is held, and the
    /// machine emits each transition once, so a pruned key is never asked for again.
    pub fn decide(&mut self, transitions: &[Transition], view: &FleetView) -> Vec<Notice> {
        let mut out = Vec::new();
        for t in transitions {
            let (key, kind, session_id, since_ms) = match t {
                Transition::Blocked {
                    id,
                    reason,
                    since_ms,
                } => (
                    format!("b:{id}:{since_ms}"),
                    NoticeKind::Blocked(reason.clone()),
                    Some(id),
                    *since_ms,
                ),
                Transition::Errored {
                    id,
                    message,
                    since_ms,
                } => (
                    format!("e:{id}:{since_ms}"),
                    NoticeKind::Errored(message.clone()),
                    Some(id),
                    *since_ms,
                ),
                Transition::PlanLimitHit { limit, since_ms } => (
                    format!("p:{}", limit.resets_at_s),
                    NoticeKind::PlanLimit(limit.clone()),
                    None,
                    *since_ms,
                ),
            };
            if since_ms < self.started_ms || self.sent.contains(&key) {
                continue;
            }
            let pid = match session_id {
                // Transitions are one-shot; a session missing from the view has ended.
                Some(id) => match view.ships.iter().find(|s| &s.id == id) {
                    Some(s) => Some(s.pid),
                    None => continue,
                },
                None => None,
            };
            self.sent.insert(key.clone());
            self.order.push_back(key);
            let id = format!("ccw-{}-{}", self.started_ms, self.next);
            self.next += 1;
            if let (Some(sid), Some(pid)) = (session_id, pid) {
                self.targets.push_back((id.clone(), sid.clone(), pid));
                if self.targets.len() > KEEP_TARGETS {
                    self.targets.pop_front();
                }
            }
            out.push(Notice {
                id,
                kind,
                session_id: session_id.cloned(),
                pid,
                since_ms,
            });
        }
        out
    }

    /// The session id and pid a click on the notice should go to.
    pub fn target(&self, notice_id: &str) -> Option<(String, u32)> {
        self.targets
            .iter()
            .find(|(id, _, _)| id == notice_id)
            .map(|(_, sid, pid)| (sid.clone(), *pid))
    }

    /// Forgets old keys: keeps the newest `KEEP_LIVE_KEYS` of each live
    /// session and the newest `KEEP_KEYS` of the rest.
    pub fn prune(&mut self, live_ids: &[String]) {
        let owner = |key: &str| -> Option<String> {
            let rest = key.strip_prefix("b:").or_else(|| key.strip_prefix("e:"))?;
            let (id, _) = rest.rsplit_once(':')?;
            live_ids.iter().find(|l| *l == id).cloned()
        };
        // Keys are in the order they were sent, not by `since_ms`: late hook lines can send an
        // older one after a newer one. Newest first, so the first keys met are the ones kept.
        let mut per_session: BTreeMap<String, usize> = BTreeMap::new();
        let mut others = 0;
        let mut kept = VecDeque::new();
        for key in self.order.drain(..).rev() {
            let keep = if let Some(id) = owner(&key) {
                let n = per_session.entry(id).or_insert(0);
                *n += 1;
                *n <= KEEP_LIVE_KEYS
            } else {
                others += 1;
                others <= KEEP_KEYS
            };
            if keep {
                kept.push_front(key);
            } else {
                self.sent.remove(&key);
            }
        }
        self.order = kept;
    }

    /// How many keys are held, for the soak test.
    pub fn keys_len(&self) -> usize {
        self.sent.len()
    }
}

#[cfg(test)]
mod tests;
