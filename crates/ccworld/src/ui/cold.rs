//! When a session's prompt cache goes cold, and how far its ship is encased in crystal for it:
//! nothing until the last ten minutes of the cache's life (or its last half, if shorter), then
//! a slow freeze that is complete when the cache expires.
//!
//! Must not know: pixels, files, how the cache's life was read.

#[cfg(test)]
mod tests;
mod trace;

pub use trace::Bands;

use crate::model::types::{CacheClock, FleetView, Session};
use crate::ui::ships::Placed;
use crate::world::crystal::FULL;

/// The smallest conversation that freezes, in tokens sent by its last main request: below it,
/// a cold cache costs too little to be worth a look.
pub const COLD_FROM_TOKENS: u64 = 50_000;
/// The longest freeze, in milliseconds: the last ten minutes of the cache's life.
pub const WINDOW_MS: u64 = 600_000;

/// A cache that is going cold or has gone cold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cold {
    /// How far the ship is encased, `0..=FULL`.
    pub amount: u16,
    /// Milliseconds until the cache expires; `None` once it has.
    pub left_ms: Option<u64>,
    /// The tokens the next message will read again, cold or not.
    pub tokens: u64,
}

/// The state of the cache `c` at `now_ms`: `None` while it is warm and outside its freeze
/// window, and for a conversation under `COLD_FROM_TOKENS`.
pub fn cold(c: &CacheClock, now_ms: u64) -> Option<Cold> {
    if c.tokens < COLD_FROM_TOKENS || c.lifetime_ms == 0 {
        return None;
    }
    let expires = c.sent_ms.saturating_add(c.lifetime_ms);
    let window = WINDOW_MS.min(c.lifetime_ms / 2).max(1);
    let gone = now_ms.checked_sub(expires - window)?;
    let amount = (gone.min(window) * u64::from(FULL) / window).min(u64::from(FULL));
    Some(Cold {
        amount: u16::try_from(amount).unwrap_or(FULL),
        left_ms: expires.checked_sub(now_ms).filter(|&l| l > 0),
        tokens: c.tokens,
    })
}

/// The state of `s`'s cache at `now_ms`, as [`cold`] gives it.
pub fn cold_of(s: &Session, now_ms: u64) -> Option<Cold> {
    s.cache.and_then(|c| cold(&c, now_ms))
}

/// The cold word of a ship's label: `cold in 8m` while the cache is going cold, the minutes
/// rounded up, and `cold 158k` once it has, with the tokens the next message re-reads.
pub fn label_text(c: &Cold) -> String {
    match c.left_ms {
        Some(left) => format!("cold in {}m", left.div_ceil(60_000)),
        None => format!("cold {}k", c.tokens / 1000),
    }
}

/// What the panel says of a cache going cold, and what to do about it.
pub fn panel_text(c: &Cold) -> String {
    match c.left_ms {
        Some(left) => format!(
            "Cold in {}m. Any message keeps it warm; /compact is cheap now.",
            left.div_ceil(60_000)
        ),
        None => format!(
            "Cold. Next message re-reads {}k. /clear if you don't need the history.",
            c.tokens / 1000
        ),
    }
}

/// Sets the crystal of every ship in `placed` from its session's cache at `now_ms`.
pub fn chill(placed: &mut [Placed], view: &FleetView, now_ms: u64) {
    for p in placed {
        let s = view.ships.get(p.ship_idx);
        p.draw.fx.cold = s.and_then(|s| cold_of(s, now_ms)).map_or(0, |c| c.amount);
    }
}
