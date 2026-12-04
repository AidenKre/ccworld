//! The compaction sweep: a ship's lit gun ports go dark from the bow back to the stern, in
//! place, when its session compacts.
//!
//! Must not know: sessions, how a compaction is detected, or where the ship sails.

#[cfg(test)]
mod tests;

use super::effects::ShipFx;
use super::ship::ShipLook;

/// How long the lit ports take to go dark, in milliseconds.
pub const SWEEP_MS: u64 = 800;
/// How long the ports stay dark after the sweep, before the new context shows.
pub const SWEEP_HOLD_MS: u64 = 200;
/// The share (of 256) from which ports are red, 90% as the context reading colours them.
const RED_FROM: u16 = 230;

/// `look` as drawn now: while a compaction is fresh the lit share shrinks to nothing, stays
/// dark for the hold, and after that the look is its own again.
pub fn swept_look(look: &ShipLook, fx: &ShipFx) -> ShipLook {
    let Some(ms) = fx.compacted_ms.filter(|&ms| ms < SWEEP_MS + SWEEP_HOLD_MS) else {
        return look.clone();
    };
    let left = SWEEP_MS.saturating_sub(ms);
    // Stern-first ports mean a smaller share darkens the bow ones first.
    let lit = u64::from(fx.pre_lit.min(256)) * left / SWEEP_MS;
    ShipLook {
        ports_lit: u16::try_from(lit).unwrap_or(0),
        ports_red: fx.pre_lit >= RED_FROM,
        ..look.clone()
    }
}
