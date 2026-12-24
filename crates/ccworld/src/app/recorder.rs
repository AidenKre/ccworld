//! What the tick tells whoever records its frames. In a dev build that is the profiler's
//! counters; a normal install has nobody to tell (docs/decisions/0139).
//!
//! Must not know: who records, or what is kept.

use ccworld_term::PresentStats;

use crate::model::types::FleetView;

/// One tick as a recorder is told of it.
pub struct Tick<'a> {
    /// The fleet the tick worked on.
    pub view: &'a FleetView,
    /// The window's columns and rows.
    pub size: (u16, u16),
    /// Whether the token table is open.
    pub token_table: bool,
    /// Whether the token worker is reading transcripts.
    pub token_worker_busy: bool,
    /// The microseconds of each phase of the frame and what was handed to the terminal for
    /// it; `None` while the picture is out of sight or the terminal is not reading, and so no
    /// frame was drawn. The frame is written to the terminal by a thread of its own, so the
    /// present phase is the diff and the hand-over, not the write (docs/decisions/0190).
    pub drawn: Option<([u64; 4], PresentStats)>,
}

/// Takes the figures of each tick of a run.
pub trait Recorder: Send + Sync {
    /// Takes one tick. Called on the frame loop, so it must not block.
    fn tick(&self, tick: &Tick<'_>);
}
