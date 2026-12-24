//! The frames between two ticks that move only the snow: when one falls due and how it is
//! drawn (docs/decisions/0123). A snow frame polls nothing, advances no fleet, sends no notice
//! and lays out no label; it moves the flakes of the last frame and shows what they touched.
//!
//! Must not know: file formats, escape bytes.

use std::io;

use ccworld_term::Terminal;

use super::trace;
use crate::app::state::App;
use crate::ui::compose::{Fit, fit};

/// Milliseconds after a tick at which the frame between it and the next falls due.
pub(super) const SNOW_FRAME_MS: u64 = 100;

/// When the snow frame after the last tick falls due; none once drawn or dropped. One slot,
/// not a queue: a frame still owed when the next tick comes is not drawn.
#[derive(Debug, Default)]
pub(super) struct SnowFrames {
    due: Option<u64>,
}

impl SnowFrames {
    /// A tick was drawn at `now_ms`: a frame falls due after it if `wanted`, and one still
    /// owed from the tick before is dropped.
    pub(super) fn after_tick(&mut self, now_ms: u64, wanted: bool) {
        self.due = wanted.then_some(now_ms + SNOW_FRAME_MS);
    }

    /// `wait_ms`, the wait for the next input or tick, cut short for a snow frame due sooner.
    pub(super) fn cut(&self, wait_ms: u64, now_ms: u64) -> u64 {
        self.due
            .map_or(wait_ms, |due| wait_ms.min(due.saturating_sub(now_ms)))
    }

    /// The moment of the snow frame owed at `now_ms` if its time has passed, taking it; none
    /// while it is not yet due.
    pub(super) fn take_late(&mut self, now_ms: u64) -> Option<u64> {
        let at = self.due.filter(|at| *at <= now_ms)?;
        self.due = None;
        Some(at)
    }

    /// Whether to draw the snow frame at `now_ms`; says so once.
    pub(super) fn due(&mut self, now_ms: u64) -> bool {
        let due = self.due.is_some_and(|at| at <= now_ms);
        if due {
            self.due = None;
        }
        due
    }
}

impl App {
    /// Whether a box, the settings screen, the token table, the watch, the porthole or the
    /// legend, is open over the picture.
    pub(super) fn boxed(&self) -> bool {
        self.settings.is_some()
            || self.usage_open()
            || self.watch_open()
            || self.porthole_open()
            || self.legend.is_some()
    }

    /// Whether the frame drawn on a tick is followed by one that moves the snow: the snow has
    /// a layer at 10 frames a second, the window holds the picture, it is in sight and no box
    /// is open. Behind a box the snow moves with the ticks (docs/decisions/0126).
    pub(super) fn wants_snow_frames(&self, term: &dyn Terminal) -> bool {
        let (cols, rows) = term.size();
        !self.sight.paused()
            && !self.boxed()
            && self.composer.snow().is_fast()
            && fit(cols, rows) == Fit::Fits
    }

    /// Draws the snow of the last tick's frame at `now_ms`, changing only the cells the flakes
    /// touched, and presents them. Draws nothing before the first tick, while the picture is
    /// out of sight, while the terminal is not reading or while a box is open. Where the composer cannot (the window changed
    /// size, a ring of light is out) the whole frame is drawn again with the snow at its new
    /// moment.
    pub(super) fn snow_frame(&mut self, term: &mut dyn Terminal, now_ms: u64) -> io::Result<()> {
        let Some(at_ms) = self
            .anim_at_ms
            .filter(|_| !self.sight.paused() && !self.boxed())
        else {
            return Ok(());
        };
        if !self.reads(term, at_ms) {
            return Ok(());
        }
        // Derived, not taken from `animation_ms`, which would move the tick's own moment.
        let t_ms = (self.anim_ms + now_ms.saturating_sub(at_ms)).max(self.snow_ms);
        let mut timer =
            trace::FrameTimer::start_for(self.profile.is_some() || self.marks.is_some());
        let size = term.size();
        let touched = match self.shown.take() {
            Some(mut frame) if (frame.cols(), frame.rows()) == size => self
                .composer
                .snow_frame(t_ms, &mut frame)
                .map(|cells| (frame, cells)),
            _ => None,
        };
        let Some((frame, cells)) = touched else {
            self.snow_ms = t_ms;
            return self.redraw(term);
        };
        self.snow_ms = t_ms;
        timer.end(trace::Phase::Compose);
        let shown = term.present_touched(&frame, &cells);
        timer.end(trace::Phase::Present);
        self.shown = Some(frame);
        if self.profile.is_some() || self.marks.is_some() {
            let view = self.fleet.view(at_ms);
            self.end_tick(&view, term, &timer, true);
        }
        shown
    }
}
