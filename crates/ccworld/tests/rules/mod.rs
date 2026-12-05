//! The rules every tick of every run must keep, written once: the scenario stories call them
//! after each step, and the animation pins, the random generators and the byte-stream checker
//! call the same `Watch`. A rule returns `Ok` or one short line starting `rule N:`.
//!
//! Must not know: how a run is driven (clock, files, hooks), or the app's types. A rule sees
//! the bytes written, what the model says (`Known`) and the sizes the app reports.

mod flow;
mod shown;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;

use ccworld_term::Notification;
use ccworld_term::testutil::{Screen, Shown};

pub(crate) use shown::{Known, State};

/// What a run has after one tick.
pub(crate) struct Tick<'a> {
    /// The bytes written since the previous tick, one slice per write.
    pub(crate) writes: &'a [Vec<u8>],
    /// What the model says each session is; `None` when the caller does not know, which
    /// skips the rules that compare the screen with the model.
    pub(crate) known: Option<&'a [Known]>,
    /// Whether a one-shot event (a voyage, flare, freeze-over, thaw, sweep, glide) began at this
    /// tick without the model or a notice showing it. The watch also sees state changes and
    /// new notices for itself, and the first tick is the start-up sail-in.
    pub(crate) event: bool,
    /// The app's bounded structures: live sessions, held notices, focus checks remembered,
    /// ids waiting for a file, notifier keys (`App::sizes`).
    pub(crate) sizes: (usize, usize, usize, usize, usize),
}

/// The screen a run leaves and the history the rules over time need. One `Watch` per run.
pub(crate) struct Watch {
    /// Everything written so far, played on the strict model.
    screen: Screen,
    /// Width in cells.
    cols: usize,
    /// Height in cells.
    rows: usize,
    /// Cells shown before the latest tick, for the frame's changed cells.
    before: Vec<Shown>,
    /// Changed cells of the latest frames, newest last.
    changed: VecDeque<usize>,
    /// Sessions seen so far with their state, for rule 5.
    seen: Vec<(String, State)>,
    /// Entries into an attention state after a session was first seen, for rule 5.
    reentries: usize,
    /// Notices seen so far on the current screen, to tell a new one.
    noticed: usize,
    /// Notices sent before the last resize, which the new screen no longer holds.
    earlier: Vec<Notification>,
    /// Ticks checked, for the first-paint exemption of rule 6.
    ticks: u64,
    /// Milliseconds between ticks.
    tick_ms: u64,
    /// Ticks still to pass before the frames are judged again, after a one-shot event.
    unsettled: u64,
}

impl Watch {
    /// A watch over a blank `cols` x `rows` screen on which nothing has been written, checked
    /// every `tick_ms`.
    pub(crate) fn new(cols: u16, rows: u16, tick_ms: u64) -> Watch {
        let screen = Screen::new(cols, rows);
        Watch {
            before: screen.cells().to_vec(),
            screen,
            cols: usize::from(cols),
            rows: usize::from(rows),
            changed: VecDeque::new(),
            seen: Vec::new(),
            reentries: 0,
            ticks: 0,
            noticed: 0,
            earlier: Vec::new(),
            tick_ms,
            unsettled: 0,
        }
    }

    /// The window becomes `cols` x `rows`: the screen is blank again, while the sessions seen,
    /// the notices sent and the re-entries so far still count for rule 5.
    pub(crate) fn resize(&mut self, cols: u16, rows: u16) {
        let mut earlier = std::mem::take(&mut self.earlier);
        earlier.extend_from_slice(self.screen.notices());
        let screen = Screen::new(cols, rows);
        self.before = screen.cells().to_vec();
        self.screen = screen;
        self.cols = usize::from(cols);
        self.rows = usize::from(rows);
        self.changed.clear();
        self.noticed = 0;
        self.earlier = earlier;
    }

    /// Plays the tick's writes and checks rules 1 to 7; the first break is the error.
    pub(crate) fn check(&mut self, tick: &Tick) -> Result<(), String> {
        self.play(tick.writes)?;
        let size = (self.cols, self.rows);
        let notices = self.screen.notices().len();
        let mut event = tick.event || notices > self.noticed || self.ticks == 0;
        self.noticed = notices;
        if let Some(known) = tick.known {
            shown::blocked_shows(&self.screen, size, known)?;
            shown::views_agree(&self.screen, size, known)?;
            event |= self.count_events(known);
        }
        if event {
            self.unsettled = flow::settle_ms().div_ceil(self.tick_ms.max(1));
            self.changed.clear();
        }
        shown::hud_is_clear(&self.screen, size)?;
        let mut sent = self.earlier.clone();
        sent.extend_from_slice(self.screen.notices());
        flow::one_notice_per_event(&sent, self.reentries)?;
        self.frame_budget()?;
        flow::bounded(tick.sizes, tick.known.map(<[Known]>::len))
    }

    /// Plays the writes that close the terminal (rule 1) and checks rule 8: the alternate
    /// screen is left, the cursor is shown and every mode ccworld set is off. The screen is
    /// the main one again then, so the rules about the picture's screen no longer apply.
    pub(crate) fn finish(&mut self, writes: &[Vec<u8>]) -> Result<(), String> {
        self.play(writes)?;
        flow::terminal_restored(&self.screen)
    }

    /// Plays `writes` on the strict screen; rule 1.
    fn play(&mut self, writes: &[Vec<u8>]) -> Result<(), String> {
        for bytes in writes {
            self.screen
                .try_play(bytes)
                .map_err(|e| format!("rule 1: the screen rejects the bytes: {e}"))?;
        }
        Ok(())
    }

    /// Rule 6 over the cells this tick changed.
    fn frame_budget(&mut self) -> Result<(), String> {
        let now = self.screen.cells();
        let changed = now.iter().zip(&self.before).filter(|(a, b)| a != b).count();
        self.before = now.to_vec();
        self.ticks += 1;
        // The first frame paints everything, and a one-shot event is measured, not held to the
        // budget: only settled frames are judged.
        if self.unsettled > 0 {
            self.unsettled -= 1;
        } else {
            self.changed.push_back(changed);
        }
        while self.changed.len() > flow::WINDOW {
            self.changed.pop_front();
        }
        flow::within_budget(&self.changed, now.len())
    }

    /// Notes the sessions' states, counts every move into an attention state, and says whether
    /// any session changed state.
    fn count_events(&mut self, known: &[Known]) -> bool {
        let mut moved = false;
        for k in known {
            match self.seen.iter_mut().find(|(n, _)| *n == k.name) {
                Some((_, state)) => {
                    if *state != k.state {
                        moved = true;
                        self.reentries += usize::from(k.state.is_event());
                    }
                    *state = k.state;
                }
                None => self.seen.push((k.name.clone(), k.state)),
            }
        }
        moved
    }
}
