//! Drawing the frame, and the frame a key draws ahead of its tick: when one is owed and what
//! it shows. An early frame is the last tick's moment again with the key's change in it, so the
//! animation, the sailing and the sea move on ticks alone (docs/decisions/0120). The snow does
//! not go back: it keeps the moment last shown, which a snow frame may have moved on from the
//! tick's (docs/decisions/0123).
//!
//! Must not know: file formats, escape bytes.

use std::cell::RefCell;
use std::io;

use ccworld_term::{Frame, Input, Terminal};

use super::{NO_HOOKS, TICK_MS, no_five_hour_hint, trace};
use crate::app::state::App;
use crate::model::types::FleetView;
use crate::ui::compose::{ComposeInput, Fit, fit};
use crate::ui::legend;
use crate::ui::settings::ScreenInfo;
use crate::ui::text::LocalTime;

/// Milliseconds before an owed key frame looks again at a write under way, which a terminal
/// that reads ends within a few milliseconds.
const KEY_RETRY_MS: u64 = 5;
/// The same for a terminal that is not reading: the fewest between two key frames, so the key
/// shows within that of its reading again.
const STALL_RETRY_MS: u64 = KEY_FRAME_MIN_MS;
/// Fewest milliseconds between two frames drawn for keys, which is as often as the fastest
/// macOS key repeat (30 ms) can be drawn at 272 x 80 within the CPU budget.
pub(super) const KEY_FRAME_MIN_MS: u64 = 50;
/// Cells of the window for each millisecond between key frames. Encoding and diffing, most of
/// a frame that moves nothing, cost in proportion to the cells, so this keeps the share of a
/// core that key frames take about the same at every size: 0.5% held at 30 ms repeat.
const CELLS_PER_MS: u64 = 335;

/// Least milliseconds between two frames drawn for keys in a window of `size` cells: 50 up to
/// 16,750 cells, then cells / 335, to at most a tick (docs/decisions/0120). 64 at 272 x 80.
pub(super) fn key_frame_ms(size: (u16, u16)) -> u64 {
    let cells = u64::from(size.0) * u64::from(size.1);
    (cells / CELLS_PER_MS).clamp(KEY_FRAME_MIN_MS, TICK_MS)
}

/// Whether a key waits to be drawn ahead of the next tick, and when it may be. One flag, not a
/// queue: however many keys arrive, the next frame shows them all.
#[derive(Debug, Default)]
pub(super) struct KeyFrames {
    /// A key or paste arrived since the last frame.
    owed: bool,
    /// When the last frame for a key was drawn.
    last_ms: Option<u64>,
}

impl KeyFrames {
    /// Takes note of `input`: a key or a paste is owed a frame.
    pub(super) fn note(&mut self, input: &Input) {
        self.owed |= matches!(input, Input::Key(_) | Input::Paste(_));
    }

    /// Something a key did has arrived from elsewhere, and is owed a frame.
    pub(super) fn owe(&mut self) {
        self.owed = true;
    }

    /// A tick has drawn everything.
    pub(super) fn shown(&mut self) {
        self.owed = false;
    }

    /// How long an owed frame must wait for `term`, which may still be taking a write; none
    /// when nothing is owed or a frame would be taken now.
    pub(super) fn retry_ms(&self, term: &mut dyn Terminal) -> u64 {
        if !self.owed || term.ready() {
            0
        } else if term.keeping_up() {
            KEY_RETRY_MS
        } else {
            STALL_RETRY_MS
        }
    }

    /// `wait_ms`, the wait for the next tick, cut short for a frame that is owed sooner, with
    /// `gap_ms` between frames for keys, and at least `retry_ms` before one that the terminal
    /// is not ready for.
    pub(super) fn cut(&self, wait_ms: u64, now_ms: u64, gap_ms: u64, retry_ms: u64) -> u64 {
        if self.owed {
            wait_ms.min(self.left(now_ms, gap_ms).max(retry_ms))
        } else {
            wait_ms
        }
    }

    /// Whether to draw the owed frame at `now_ms`; says so once per frame.
    pub(super) fn due(&mut self, now_ms: u64, gap_ms: u64) -> bool {
        let due = self.owed && self.left(now_ms, gap_ms) == 0;
        if due {
            self.owed = false;
            self.last_ms = Some(now_ms);
        }
        due
    }

    /// Milliseconds until another frame may be drawn for a key; none after a clock that
    /// stepped back, so that no key waits for it to catch up.
    fn left(&self, now_ms: u64, gap_ms: u64) -> u64 {
        let since = self.last_ms.and_then(|at| now_ms.checked_sub(at));
        since.map_or(0, |since| gap_ms.saturating_sub(since))
    }
}

impl App {
    /// Draws the last tick's moment again as the keys since have left it: no poll, no notice,
    /// and neither the animation clock nor the wall time on screen moves. Draws nothing before
    /// the first tick, while the picture is out of sight or while the terminal is not reading.
    pub(super) fn redraw(&mut self, term: &mut dyn Terminal) -> io::Result<()> {
        let Some(at_ms) = self.anim_at_ms.filter(|_| !self.sight.paused()) else {
            return Ok(());
        };
        if !self.reads(term, at_ms) {
            return Ok(());
        }
        let mut timer = trace::FrameTimer::start_for(self.profile.is_some());
        let view = self.fleet.view(at_ms);
        self.selection.ensure(&view);
        let shown = self.draw(&view, term, (at_ms, self.anim_ms), &mut timer);
        self.count_frame(&view, term, &timer, true);
        shown
    }

    /// Composes `view` at the wall time and the animation time of `at`, with whatever box is
    /// open over it, and presents the frame.
    pub(super) fn draw(
        &mut self,
        view: &FleetView,
        term: &mut dyn Terminal,
        at: (u64, u64),
        timer: &mut trace::FrameTimer,
    ) -> io::Result<()> {
        let (now_ms, t_ms) = at;
        // The keeper's answer says what to do about a refusal, so it gets rows of its own
        // rather than the room the top bar leaves the notices.
        let (said, flashed): (Vec<String>, Vec<String>) = self
            .flash(now_ms)
            .map(str::to_owned)
            .into_iter()
            .partition(|text| self.keeper_said.as_ref() == Some(text));
        self.composer.say_keeper(said.into_iter().next());
        let words: Vec<String> = flashed
            .into_iter()
            .chain(self.settings_notice().map(str::to_owned))
            .chain(term.remote_status())
            .chain((!view.hooks_installed).then(|| NO_HOOKS.to_owned()))
            .collect();
        timer.end(trace::Phase::Notify);
        let secs = now_ms / 1000;
        // Cached, so a frame never runs `date` for it; `at` does for a reset it has not seen.
        let now_offset_s = self.offsets.current(secs, &*self.date);
        let offsets = RefCell::new(std::mem::take(&mut self.offsets));
        let date = &*self.date;
        let offset_at = |s: u64| offsets.borrow_mut().at(s, secs, date);
        let input = ComposeInput {
            view,
            selected: self.selection.get(),
            rename: self.rename.as_ref(),
            notices: &words,
            now_ms,
            local: LocalTime::new(&offset_at, now_offset_s, self.prefs.hours),
            t_ms,
            sea_ice: self.prefs.sea_ice,
            ice_start: self.prefs.ice_start,
        };
        let (cols, rows) = term.size();
        let pictures = term.cell_pixels().is_some();
        self.composer.set_pictures(pictures);
        self.composer.offer_porthole(term.reaches_screens());
        self.composer.set_switching(term.switches_windows());
        self.composer
            .select_lighthouse(self.selection.on_lighthouse());
        // The snow keeps the moment of the last frame when a key draws between ticks.
        let snow_ms = self.snow_ms.max(t_ms);
        let mut frame =
            self.composer
                .compose_snowed_into(&input, snow_ms, cols, rows, self.shown.take());
        self.snow_ms = snow_ms;
        // R30: below the minimum window only the size message is shown, so no box over it.
        let room = fit(cols, rows) != Fit::TooSmall;
        let covered = self.draw_boxes(view, &mut frame, room, now_ms);
        for area in covered.into_iter().flatten() {
            self.composer.cover(area);
        }
        term.set_sprites(if pictures {
            self.composer.sprites()
        } else {
            Vec::new()
        });
        let boxed = room && self.boxed();
        self.offsets = offsets.into_inner();
        timer.end(trace::Phase::Compose);
        let shown = term.present(&frame);
        timer.end(trace::Phase::Present);
        // Only a snow frame reads it back, and it patches a frame without a box: for any other
        // snow it would be a second copy of what the terminal adapter already holds.
        self.shown = (self.composer.snow().is_fast() && !boxed).then_some(frame);
        shown
    }

    /// Draws the settings screen, the token table, the watch, the porthole and the legend over
    /// `frame` when `room` is left for them,
    /// and returns the boxes drawn.
    pub(super) fn draw_boxes(
        &mut self,
        view: &FleetView,
        frame: &mut Frame,
        room: bool,
        now_ms: u64,
    ) -> [Option<(u16, u16, u16, u16)>; 4] {
        let mut boxes = [None; 4];
        if let Some(screen) = self.settings.as_ref().filter(|_| room) {
            let hints = [no_five_hour_hint(view, screen.prefs())];
            let path = self.prefs_file.path().to_string_lossy();
            let info = ScreenInfo {
                path: &path,
                home: &self.home,
                problem: self.prefs_file.problem(),
                hints: &hints,
            };
            boxes[0] = screen.draw(frame, &info);
        }
        if room {
            boxes[1] = self.draw_usage(frame);
            boxes[2] = self.draw_watch(frame, view);
            boxes[3] = self
                .draw_porthole(frame, view, now_ms)
                .or_else(|| self.legend.and_then(|open| legend::draw(frame, open)));
        }
        boxes
    }
}
