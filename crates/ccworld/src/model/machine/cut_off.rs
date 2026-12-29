//! The session a plan limit stopped mid-work, once the limit has lifted: it needs the person,
//! since nothing says it goes on by itself (docs/decisions/0192).
//!
//! Must not know: files, pixels, the terminal, the UI.

use super::{Step, Tracker};
use crate::claude::sessions::SessionStatus;
use crate::model::types::{Activity, Transition};

/// How long after the lift a session is left to go on by itself, which Claude Code can be set
/// to do, before it is taken as cut off.
pub const CUT_OFF_AFTER_MS: u64 = 120_000;

/// Works the lifted limit of one poll, after every other rule. `t.lifted_ms` holds the time
/// of the lift until the session moves on or is looked at.
pub(super) fn apply(t: &mut Tracker, s: &Step, out: &mut Vec<Transition>) {
    let Some(lifted_ms) = t.lifted_ms else {
        return;
    };
    // A session that goes on with text alone sends no hook until its turn ends.
    let resumed = s.file.status_updated_at_ms.filter(|at| *at > lifted_ms);
    if let Some(at) = resumed
        && s.file.status == Some(SessionStatus::Busy)
    {
        if t.settle(Activity::Working, out) {
            t.turn_start = Some(at);
        }
    } else if matches!(t.activity, Activity::Anchored { .. })
        && s.now_ms >= lifted_ms.saturating_add(CUT_OFF_AFTER_MS)
    {
        t.activity = Activity::CutOff {
            since_ms: lifted_ms,
        };
    }
}
