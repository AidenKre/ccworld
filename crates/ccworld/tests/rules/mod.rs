//! The rules every tick of every run must keep, written once: the scenario stories call them
//! after each step, and the animation pins, the random generators and the byte-stream checker
//! call the same `Watch`. A rule returns `Ok` or one short line starting `rule N:`.
//!
//! Must not know: how a run is driven (clock, files, hooks), or the app's types. A rule sees
//! the bytes written, what the model says (`Known`) and the sizes the app reports.

#[cfg(test)]
mod anchored_tests;
mod flow;
#[cfg(test)]
mod notice_tests;
mod place;
#[cfg(test)]
mod set_tests;
pub(crate) mod shown;
#[cfg(test)]
mod step_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod window_tests;

use std::collections::VecDeque;

use ccworld_term::testutil::{Screen, Shown};
use ccworld_term::{Caps, Notification};

use place::{Placed, Rect};

pub(crate) use flow::is_leap;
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
    /// new notices for itself, and the first tick is the start-up sail-in. A run that moves
    /// the clock forward by more than [`is_leap`] says must set it: real time passing starts
    /// one-shot motion legitimately, so those frames are measured, not held to the budget.
    pub(crate) event: bool,
    /// The app's bounded structures: live sessions, held notices, focus checks remembered,
    /// ids waiting for a file, notifier keys (`App::sizes`).
    pub(crate) sizes: (usize, usize, usize, usize, usize),
}

/// How many ticks each rule judged, to show how far the rules reach.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tally {
    /// Ticks checked: rules 1, 4, 5, 7 judge all of them.
    pub(crate) ticks: u64,
    /// Ticks on which the app held a session and the window drew the picture.
    pub(crate) fleet: u64,
    /// Fleet ticks on which the model was known, so rules 2 and 3 judged them.
    pub(crate) judged: u64,
    /// Ticks on which rule 6 had a full window of settled frames.
    pub(crate) budgeted: u64,
}

impl Tally {
    /// A tally of nothing.
    pub(crate) const fn none() -> Tally {
        Tally {
            ticks: 0,
            fleet: 0,
            judged: 0,
            budgeted: 0,
        }
    }

    /// This tally and `more` together.
    pub(crate) fn plus(self, more: Tally) -> Tally {
        Tally {
            ticks: self.ticks + more.ticks,
            fleet: self.fleet + more.fleet,
            judged: self.judged + more.judged,
            budgeted: self.budgeted + more.budgeted,
        }
    }

    /// One line saying what share of ticks each rule judged: rules 1, 4, 5, 7 judge every
    /// tick and rule 8 every run's end, so the line gives rules 2 and 3 over the ticks that
    /// draw a fleet, and rule 6 over all ticks.
    pub(crate) fn line(self) -> String {
        let share = |n: u64, of: u64| (n * 100).checked_div(of).unwrap_or(0);
        format!(
            "judged: rules 1,4,5,7 100% of {} ticks; rules 2,3 {}% of {} fleet ticks; rule 6 {}%",
            self.ticks,
            share(self.judged, self.fleet),
            self.fleet,
            share(self.budgeted, self.ticks)
        )
    }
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
    /// Whether the wall clock stepped forward just before the next check, which leaves that
    /// one frame out of rule 6.
    stepped: bool,
    /// Whether the picture is found by where it is drawn (the app's window) rather than
    /// being the whole screen (a hand-built one).
    centred: bool,
    /// Whether entries into an attention state come from [`Watch::enter`] alone, not from the
    /// model's changes between the ticks it is known on.
    by_input: bool,
    /// What the terminal supports, which decides the size the picture is promised at.
    caps: Caps,
    /// How many ticks in a row the terminal answered every focus check with every window asked.
    focused_ticks: u64,
    /// What the rules judged so far.
    tally: Tally,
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
            stepped: false,
            centred: false,
            by_input: false,
            caps: Caps::default(),
            focused_ticks: 0,
            tally: Tally::default(),
        }
    }

    /// A watch over the app's own window of `cols` x `rows`: the picture is where the app
    /// draws it, centred and of the size it promises, and entries into an attention state are
    /// those the run reports with [`Watch::enter`], so none is missed between two ticks.
    pub(crate) fn in_window(cols: u16, rows: u16, tick_ms: u64) -> Watch {
        Watch {
            centred: true,
            by_input: true,
            ..Watch::new(cols, rows, tick_ms)
        }
    }

    /// Notes that an input of the run may have made a session enter an attention state, so
    /// that a notice for it is a new event (rule 5). Counting too many only lets a repeat
    /// through; the run counts only the inputs that can send a notice.
    pub(crate) fn enter(&mut self) {
        self.reentries += 1;
    }

    /// Tells the watch that the wall clock stepped forward by more than a tick just before the
    /// next check. The animation follows a forward step at once (ADR 0014), so the one frame
    /// that catches up may repaint much of the sea: rule 6 measures it and does not hold it to
    /// the budget. The frames after it are judged as usual.
    pub(crate) fn clock_stepped(&mut self) {
        self.stepped = true;
    }

    /// Tells the watch what the terminal supports (default: no text scaling).
    pub(crate) fn set_caps(&mut self, caps: Caps) {
        self.caps = caps;
    }

    /// Tells the watch, once per tick, whether the terminal now answers every focus check by
    /// naming every window asked about. After a long enough stretch of that (rule 5) no notice
    /// for a session is sent.
    pub(crate) fn all_focused(&mut self, on: bool) {
        self.focused_ticks = if on { self.focused_ticks + 1 } else { 0 };
    }

    /// What the rules judged so far.
    pub(crate) fn tally(&self) -> Tally {
        self.tally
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
        // The new screen's first paint covers every cell, as a fresh watch's does.
        self.ticks = 0;
        self.earlier = earlier;
    }

    /// Plays the tick's writes and checks rules 1 to 7; the first break is the error.
    pub(crate) fn check(&mut self, tick: &Tick) -> Result<(), String> {
        self.play(tick.writes)?;
        let size = (self.cols, self.rows);
        let placed = if self.centred {
            place::locate(&self.screen, size, self.caps)?
        } else {
            Placed::Picture(Rect::whole(size))
        };
        let notices = self.screen.notices().len();
        let fresh = self
            .screen
            .notices()
            .get(self.noticed..)
            .unwrap_or_default();
        flow::none_while_focused(fresh, self.focused_ticks, self.tick_ms)?;
        let mut event = tick.event || notices > self.noticed || self.ticks == 0;
        self.noticed = notices;
        self.tally.ticks += 1;
        let at = match placed {
            Placed::Picture(at) => Some(at),
            Placed::Notice => None,
        };
        self.tally.fleet += u64::from(at.is_some() && tick.sizes.0 > 0);
        if let Some(known) = tick.known {
            // A window that shows only its notice has no labels, bar or panel to read.
            if let Some(at) = at {
                shown::blocked_shows(&self.screen, at, known)?;
                shown::views_agree(&self.screen, at, known)?;
                self.tally.judged += 1;
            }
            event |= self.count_events(known);
        }
        if event {
            self.unsettled = flow::settle_ms().div_ceil(self.tick_ms.max(1));
            self.changed.clear();
        }
        if let Some(at) = at {
            shown::hud_is_clear(&self.screen, self.cols, at)?;
        }
        let mut sent = self.earlier.clone();
        sent.extend_from_slice(self.screen.notices());
        flow::one_notice_per_event(&sent, self.reentries)?;
        self.frame_budget()?;
        flow::bounded(tick.sizes, tick.known.map(|k| shown::ranges(k).0))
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
        // The first frame paints everything, and a one-shot event and the frame of a forward
        // clock step are measured, not held to the budget: only settled frames are judged.
        let stepped = std::mem::take(&mut self.stepped);
        if self.unsettled > 0 {
            self.unsettled -= 1;
        } else if !stepped {
            self.changed.push_back(changed);
        }
        while self.changed.len() > flow::WINDOW {
            self.changed.pop_front();
        }
        self.tally.budgeted += u64::from(self.changed.len() >= flow::WINDOW);
        flow::within_budget(&self.changed, now.len())
    }

    /// Notes the sessions' states, counts every move into an attention state, and says whether
    /// any session changed state.
    fn count_events(&mut self, known: &[Known]) -> bool {
        let mut moved = false;
        for k in known.iter().filter(|k| k.firm()) {
            match self.seen.iter_mut().find(|(n, _)| *n == k.name) {
                Some((_, state)) => {
                    if *state != k.state {
                        moved = true;
                        self.reentries += usize::from(k.state.is_event() && !self.by_input);
                    }
                    *state = k.state;
                }
                None => self.seen.push((k.name.clone(), k.state)),
            }
        }
        moved
    }
}
