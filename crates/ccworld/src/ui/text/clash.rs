//! The words of line one for a file another session edited too.
//!
//! Must not know: files, terminal bytes, colours, where anything is placed.

use super::{Seg, Tone, ago, seg, tidy};
use crate::model::types::{FleetView, Session};

#[cfg(test)]
mod tests;

/// `also edited by api: routes.rs, 3m ago`, or for another worktree `api edited this in another
/// worktree: …`, the age being that of the other session's edit; `None` without a clash, or
/// without the other session in `view`.
pub(super) fn words(s: &Session, view: &FleetView, now_ms: u64) -> Option<Seg> {
    let clash = view.clashes.get(&s.id)?;
    let other = tidy(&view.session(&clash.other)?.name);
    let who = if clash.weak {
        format!("{other} edited this in another worktree")
    } else {
        format!("also edited by {other}")
    };
    let text = format!(
        "{who}: {}, {} ago",
        tidy(&clash.file),
        ago(now_ms.saturating_sub(clash.at_ms))
    );
    Some(seg(text, Tone::Alert))
}
