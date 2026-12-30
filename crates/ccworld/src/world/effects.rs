//! Per-ship effect inputs as plain numbers: how long a ship has burned or been frozen, how
//! cold its prompt cache is, how heavy its catch is, how many dories it tows, a fresh
//! compaction, and the corks of the net it trails.
//!
//! Must not know: sessions, files, cells.

use ccworld_term::Rgb;

use super::dory::Crew;

/// Stands in for "how long ago" when an effect began before ccworld opened: old enough that
/// no start-up flare, freeze-over or sweep plays for it.
pub const OLD_MS: u64 = 3_600_000;

/// What a ship's effects are drawn from, beyond its look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShipFx {
    /// Some while the ship burns: milliseconds since ccworld first saw the error, `OLD_MS`
    /// when it was there before ccworld opened.
    pub error_ms: Option<u64>,
    /// Some while the ship is frozen: milliseconds since ccworld first saw the freeze,
    /// `OLD_MS` when it was there before ccworld opened.
    pub frozen_ms: Option<u64>,
    /// How far the ship is encased in crystal because its prompt cache is going cold:
    /// 0 warm, `world::crystal::FULL` (256) cold.
    pub cold: u16,
    /// The catch: 0 none, 1 slow, 2 steady, 3 heavy.
    pub catch: u8,
    /// Live subagents, the true count; a drawing may show fewer.
    pub subagents: u32,
    /// Milliseconds since ccworld first saw a new compaction; `None` when there is none or it
    /// was there before ccworld opened.
    pub compacted_ms: Option<u64>,
    /// Gun ports lit just before that compaction, `0..=256`; 256 when unknown.
    pub pre_lit: u16,
    /// The ship is sailing between slots.
    pub underway: bool,
    /// The dories lowered for the subagents, as of the last tick.
    pub crew: Crew,
    /// The colour of the corks on the scrap of net at its stern; `None` for no scrap.
    pub corks: Option<Rgb>,
}
