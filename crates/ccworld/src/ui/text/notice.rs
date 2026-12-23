//! The words of desktop notifications.
//!
//! Must not know: files, terminal bytes, colours, where anything is placed.

use super::{LocalTime, error_text, reset_text, tidy};
use crate::model::notify::{Notice, NoticeKind};
use crate::model::types::{BlockReason, FleetView};

/// Title and body of a desktop notification. Bodies name the tool, never the command, and never
/// quote a question: they may show on a lock screen.
#[must_use]
pub fn notice_text(n: &Notice, view: &FleetView, now_s: u64, local: LocalTime) -> (String, String) {
    let name = n
        .session_id
        .as_ref()
        .and_then(|id| view.session(id))
        .map_or_else(|| "a session".to_string(), |s| tidy(&s.name));
    match &n.kind {
        NoticeKind::Blocked(reason) => {
            let body = match reason {
                BlockReason::Permission { tool } => format!("permission: {}", tidy(tool)),
                BlockReason::Question => "question waiting".to_string(),
                BlockReason::Plan => "plan ready for approval".to_string(),
                BlockReason::Waiting => "waiting for you".to_string(),
            };
            (format!("{name} needs you"), body)
        }
        NoticeKind::Errored(message) => (
            format!("{name} stopped with an error"),
            error_text(message).unwrap_or_else(|| "see the session".to_string()),
        ),
        NoticeKind::PlanLimit(limit) => (
            "Plan limit reached".to_string(),
            reset_text(limit.resets_at_s, now_s, local),
        ),
    }
}
