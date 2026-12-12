//! Which top bar fits: the one with the most countdowns that leaves the bar whole and every
//! notice whole beside it. A countdown is the first thing to go when room runs short.
//!
//! Must not know: how the words are made, files or terminal bytes.

use super::{Hud, cells, place_notice};
use crate::ui::countdown::Counting;
use crate::ui::text::{Seg, top_bar, top_bar_counting};

/// The top bar of `hud` for a grid `w` columns wide, with the countdowns of the first step of
/// [`Counting::LADDER`] at which the bar fits between its two margins and the whole of `notice`
/// fits beside it at least `NOTICE_GAP` away. When none does, the bar without countdowns,
/// which the caller cuts to the grid as it always did.
pub(super) fn bar_for(hud: &Hud, w: u16, notice: &str) -> Vec<Seg> {
    let edge = w - 1;
    for counting in Counting::LADDER {
        let segs = top_bar_counting(hud.view, hud.now_ms, hud.local, counting);
        let end = u16::try_from(1 + cells(&segs)).unwrap_or(u16::MAX);
        let beside = notice.is_empty()
            || place_notice(end, edge, notice).is_some_and(|(_, shown)| shown == notice);
        if end <= edge && beside {
            return segs;
        }
    }
    top_bar(hud.view, hud.now_ms, hud.local)
}

#[cfg(test)]
mod tests;
