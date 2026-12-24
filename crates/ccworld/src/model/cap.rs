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

/// The order ships are given up in: the highest `keep_rank` first, the longest idle first
/// within a rank, a tie in favour of the one earlier in `ships`.
fn give_up(i: usize, s: &Session) -> (std::cmp::Reverse<u8>, u64, usize) {
    (std::cmp::Reverse(keep_rank(&s.activity)), idle_since(s), i)
}

/// The drawn ship that gives up its place while the `selected` one, a hidden one, is drawn: the
/// first to give up among those of the selected ship's zone, so that one berth changes and no
/// more, else among all of them. `None` when the selected ship is not hidden.
#[must_use]
pub fn stand_down<'a>(
    ships: &'a [Session],
    hidden: &BTreeSet<String>,
    selected: &str,
) -> Option<&'a str> {
    let chosen = ships
        .iter()
        .find(|s| s.id == selected && hidden.contains(selected))?;
    let zone = chosen.activity.zone();
    let drawn = ships
        .iter()
        .enumerate()
        .filter(|(_, s)| !hidden.contains(&s.id));
    drawn
        .min_by_key(|(i, s)| (s.activity.zone() != zone, give_up(*i, s)))
        .map(|(_, s)| s.id.as_str())
}

/// The ids of the ships beyond [`MAX_SHIPS`] that are not drawn: those with the highest
/// `keep_rank`, the longest idle first within a rank; a tie drops the one earlier in `ships`.
#[must_use]
pub fn hidden_ids(ships: &[Session]) -> BTreeSet<String> {
    let extra = ships.len().saturating_sub(MAX_SHIPS);
    let mut order: Vec<(std::cmp::Reverse<u8>, u64, usize)> = ships
        .iter()
        .enumerate()
        .map(|(i, s)| give_up(i, s))
        .collect();
    order.sort_unstable();
    order
        .into_iter()
        .take(extra)
        .map(|(_, _, i)| ships[i].id.clone())
        .collect()
}
