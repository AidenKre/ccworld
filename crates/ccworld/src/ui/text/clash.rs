//! The words of line one for a file another session edited too.
//!
//! Must not know: files, terminal bytes, colours, where anything is placed.

use super::{SEP, Seg, Tone, ago, seg, tidy};
use crate::model::types::{FleetView, Session};

#[cfg(test)]
mod tests;

/// `· also edited by api: routes.rs, 3m ago`, the age being that of the other session's edit;
/// nothing without a clash, or without the other session in `view`.
pub(super) fn words(s: &Session, view: &FleetView, now_ms: u64) -> Vec<Seg> {
    let Some(clash) = view.clashes.get(&s.id) else {
        return Vec::new();
    };
    let Some(other) = view.session(&clash.other) else {
        return Vec::new();
    };
    let apart = if clash.weak {
        " in another worktree"
    } else {
        ""
    };
    let text = format!(
        "also edited by {}{apart}: {}, {} ago",
        tidy(&other.name),
        tidy(&clash.file),
        ago(now_ms.saturating_sub(clash.at_ms))
    );
    vec![seg(SEP, Tone::Dim), seg(text, Tone::Alert)]
}
