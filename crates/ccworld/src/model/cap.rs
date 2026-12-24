//! The ship cap (R35): which sessions' ships are left out of the picture once there are more
//! than [`MAX_SHIPS`].
//!
//! Only the picture is capped. A ship left out stays in the fleet, so it keeps its Tab entry, its
//! panel and its notices; the top bar counts it as `+N`.
//!
//! Must not know: files, pixels, the terminal, the UI.

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use crate::model::types::{Activity, Session};

/// The most ships drawn at once; the rest are counted and not drawn.
pub const MAX_SHIPS: usize = 12;

/// How much a ship is worth keeping: lower is kept longer. Blocked and Error come first, then
/// Working, then Done, then cut off, then Anchored and Limited.
fn keep_rank(a: &Activity) -> u8 {
    match a {
        Activity::Blocked { .. } | Activity::Error { .. } => 0,
        Activity::Background {
            agents: 0,
            seen: false,
            ..
        }
        | Activity::Done { .. } => 2,
        Activity::CutOff { .. } => 3,
        Activity::Background { agents: 0, .. }
        | Activity::Anchored { .. }
        | Activity::Limited { .. } => 4,
        Activity::Working | Activity::Background { .. } => 1,
    }
}

/// When the ship last changed: the start of its state, or for a working one the start of its
/// turn. A fixed moment, not the latest event, so a crowd of busy ships does not swap places
/// with every hook event.
fn idle_since(s: &Session) -> u64 {
    s.activity
        .since_ms()
        .or(s.turn_started_ms)
        .unwrap_or_default()
}

/// The ids of the ships beyond [`MAX_SHIPS`] that are not drawn. The ships dropped are those
/// with the highest `keep_rank`, the longest idle first within a rank; a tie drops the one
/// earlier in `ships`.
#[must_use]
pub fn hidden_ids(ships: &[Session]) -> BTreeSet<String> {
    let extra = ships.len().saturating_sub(MAX_SHIPS);
    let mut order: Vec<(std::cmp::Reverse<u8>, u64, usize)> = ships
        .iter()
        .enumerate()
        .map(|(i, s)| (std::cmp::Reverse(keep_rank(&s.activity)), idle_since(s), i))
        .collect();
    order.sort_unstable();
    order
        .into_iter()
        .take(extra)
        .map(|(_, _, i)| ships[i].id.clone())
        .collect()
}
