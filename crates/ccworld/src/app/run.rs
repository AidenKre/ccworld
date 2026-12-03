//! The tick and the main loop: input is read until the next tick is due, then the sources are
//! polled, the fleet advanced, notices decided, held for a focus answer and sent, and a frame
//! presented. Nothing on this path waits on the terminal: switches and focus checks are queued
//! in the adapter and answered as input.
//!
//! Must not know: file formats, escape bytes.

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io;
use std::time::Duration;

use ccworld_term::{Notification, Terminal};

use crate::app::sources::Sources;
use crate::app::state::App;
use crate::model::notify::Notice;
use crate::model::types::{Activity, FleetView};
use crate::ui::compose::ComposeInput;
use crate::ui::text::notice_text;

/// Milliseconds between ticks: 5 frames a second.
pub const TICK_MS: u64 = 200;
/// Longest a notice waits for the answer to whether its window has focus.
pub const HOLD_MS: u64 = 500;
/// Least time between focus checks made only to see whether a Done ship was looked at.
pub const FOCUS_POLL_MS: u64 = 1_000;
/// Milliseconds between marking the live sessions' renames seen and saving them.
pub const NAMES_SAVE_MS: u64 = 3_600_000;
/// Milliseconds between prunes of the notifier's memory.
const PRUNE_MS: u64 = 60_000;
/// Most notices held at once; past it the oldest is sent without waiting.
const HELD_MAX: usize = 64;
/// Shown when Claude Code runs no ccworld hooks, so blocked sessions go unseen.
pub const NO_HOOKS: &str = "no hooks: run ccworld setup to see blocked sessions";

impl App {
    /// One tick at `now_ms`: polls `sources`, advances the fleet, holds new notices until a
    /// focus answer or [`HOLD_MS`] and sends those whose window is not focused, then presents a
    /// frame. Fails only when the frame cannot be presented, which ends the app.
    pub fn tick(
        &mut self,
        sources: &mut Sources,
        term: &mut dyn Terminal,
        now_ms: u64,
    ) -> io::Result<()> {
        let mut snap = sources.poll(now_ms);
        let focused = self.take_focused();
        snap.focused.clone_from(&focused);
        let transitions = self.fleet.update(&snap);
        self.keep_names(now_ms);
        let view = self.fleet.view(now_ms);
        self.selection.ensure(&view);
        let notices = self.notifier.decide(&transitions, &view);
        let send = self.hold(notices, &focused, now_ms);
        self.ask_focus(&view, term, now_ms);

        let secs = now_ms / 1000;
        self.offsets.current(secs, &*self.date);
        let offsets = RefCell::new(std::mem::take(&mut self.offsets));
        let date = &*self.date;
        let offset_at = |s: u64| offsets.borrow_mut().at(s, secs, date);
        for n in send {
            let (title, body) = notice_text(&n, &view, secs, &offset_at);
            let note = Notification {
                id: n.id,
                title,
                body,
            };
            if let Err(e) = term.notify(&note)
                && !self.notify_failed
            {
                self.notify_failed = true;
                self.flash = Some((format!("could not send a notification: {e}"), now_ms));
            }
        }
        let words: Vec<String> = self
            .flash(now_ms)
            .map(str::to_owned)
            .into_iter()
            .chain(term.remote_status())
            .chain((!view.hooks_installed).then(|| NO_HOOKS.to_owned()))
            .collect();
        let input = ComposeInput {
            view: &view,
            selected: self.selection.get(),
            rename: self.rename.as_ref(),
            notices: &words,
            now_ms,
            offset_at: &offset_at,
            t_ms: now_ms.saturating_sub(self.started_ms),
        };
        let (cols, rows) = term.size();
        let frame = self.composer.compose(&input, cols, rows, term.caps());
        self.offsets = offsets.into_inner();
        term.present(&frame)
    }

    /// Persists renames `/clear` carried to a new id, saves the renames once an hour and
    /// prunes the notifier once a minute, so neither grows over a day.
    fn keep_names(&mut self, now_ms: u64) {
        for (from, to) in self.fleet.take_carried() {
            if let Err(e) = self.names.carry(&from, &to, now_ms) {
                self.flash = Some((format!("could not save the name: {e}"), now_ms));
            }
        }
        if now_ms.saturating_sub(self.names_saved_ms) >= NAMES_SAVE_MS {
            self.names_saved_ms = now_ms;
            if let Err(e) = self.names.touch_and_save(&self.fleet.live_ids(), now_ms) {
                self.flash = Some((format!("could not save the names: {e}"), now_ms));
            }
        }
        if now_ms.saturating_sub(self.pruned_ms) >= PRUNE_MS {
            self.pruned_ms = now_ms;
            self.notifier.prune(&self.fleet.live_ids());
        }
    }

    /// Holds `notices` that have a window and returns those to send now: the ones without a
    /// window, the held ones whose check was answered or that waited [`HOLD_MS`], unless their
    /// pid is in `focused`, and the oldest past [`HELD_MAX`].
    fn hold(&mut self, notices: Vec<Notice>, focused: &BTreeSet<u32>, now_ms: u64) -> Vec<Notice> {
        let answered = std::mem::take(&mut self.answered);
        let mut send = Vec::new();
        let mut kept = Vec::new();
        for (n, at) in self.held.drain(..) {
            let pid = n.pid.unwrap_or_default();
            if !answered.contains(&pid) && now_ms.saturating_sub(at) < HOLD_MS {
                kept.push((n, at));
            } else if !focused.contains(&pid) {
                send.push(n);
            }
        }
        self.held = kept;
        for n in notices {
            if n.pid.is_some() {
                self.held.push((n, now_ms));
            } else {
                send.push(n);
            }
        }
        let over = self.held.len().saturating_sub(HELD_MAX);
        send.extend(self.held.drain(..over).map(|(n, _)| n));
        send
    }

    /// Asks which windows have focus when a held notice needs the answer, or at most once per
    /// [`FOCUS_POLL_MS`] while a Done ship is visible; one check at a time, and one that went
    /// unanswered for [`FOCUS_POLL_MS`] is given up.
    fn ask_focus(&mut self, view: &FleetView, term: &mut dyn Terminal, now_ms: u64) {
        let since = self.last_focus_ask_ms.map(|t| now_ms.saturating_sub(t));
        let quiet = since.is_none_or(|s| s >= FOCUS_POLL_MS);
        if self.asked.is_some() && !quiet {
            return;
        }
        let done: BTreeSet<u32> = view
            .ships
            .iter()
            .filter(|s| matches!(s.activity, Activity::Done { .. }))
            .map(|s| s.pid)
            .collect();
        let held: BTreeSet<u32> = self.held.iter().filter_map(|(n, _)| n.pid).collect();
        if held.is_empty() && (done.is_empty() || !quiet) {
            return;
        }
        let pids: Vec<u32> = held.union(&done).copied().collect();
        term.request_focused(&pids);
        self.asked = Some(pids);
        self.last_focus_ask_ms = Some(now_ms);
    }
}

/// Runs `app` until it quits, `max_ticks` ticks have run, or a frame cannot be presented.
/// Input is read until the next tick is due; ticks fall [`TICK_MS`] apart on `clock`, and one
/// that fell behind by more than a tick starts the count again from now.
pub fn run(
    app: &mut App,
    sources: &mut Sources,
    term: &mut dyn Terminal,
    clock: &dyn Fn() -> u64,
    max_ticks: Option<u64>,
) -> io::Result<()> {
    let mut next = clock();
    let mut ticks = 0;
    loop {
        let wait = next.saturating_sub(clock());
        for input in term.poll_input(Duration::from_millis(wait)) {
            app.handle(&input, term, clock());
        }
        if app.quit_requested() {
            return Ok(());
        }
        let now = clock();
        if now >= next {
            app.tick(sources, term, now)?;
            next = if now - next > TICK_MS {
                now + TICK_MS
            } else {
                next + TICK_MS
            };
            ticks += 1;
            if max_ticks.is_some_and(|m| ticks >= m) {
                return Ok(());
            }
        }
    }
}
