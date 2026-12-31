//! The tick and the main loop: input is read until the next tick is due, then the sources are
//! polled, the fleet advanced, notices decided, held for a focus answer and sent, and a frame
//! presented. A key is drawn ahead of its tick (`redraw`), and a notice the terminal refuses is
//! kept (`notices`). While the picture is out of sight, or the terminal is not reading, no frame
//! is composed or presented, and all the rest goes on (docs/decisions/0099, 0190). Nothing on
//! this path waits for the terminal to read a frame: the adapter hands it to a thread, and
//! switches, focus checks and visibility checks are queued there and answered as input.
//!
//! Must not know: file formats, escape bytes.

pub mod demo;
mod notices;
mod redraw;
mod snowing;
#[cfg(test)]
mod tests;
mod trace;

use std::collections::BTreeSet;
use std::io;
use std::time::Duration;

use ccworld_term::{Input, Terminal};

use crate::app::marks::{Job, mark};
use crate::app::recorder::Tick;
use crate::app::sources::Sources;
use crate::app::state::{App, LateSnow};
use crate::app::title::title;
use crate::debug::{self, Level};
use crate::model::notify::Notice;
use crate::model::types::{Activity, FleetView, Transition};
use crate::prefs::{Prefs, SeaIce};
use redraw::{KeyFrames, key_frame_ms};
use snowing::SnowFrames;

/// Milliseconds between ticks: 5 frames a second.
pub const TICK_MS: u64 = 200;
/// Longest a notice waits for the answer to whether its window has focus.
pub const HOLD_MS: u64 = 500;
/// Least time between focus checks made only to see whether a Done or cut off session was
/// looked at.
pub const FOCUS_POLL_MS: u64 = 1_000;
/// Milliseconds between marking the live sessions' renames seen and saving them.
pub const NAMES_SAVE_MS: u64 = 3_600_000;
/// How long a focus check may go unanswered before another is asked. The terminal answers
/// within its 250 ms deadline, or up to 1.25 s when a window switch is queued ahead; while
/// remote control is down an answer may never come.
pub const ASK_DEADLINE_MS: u64 = 5_000;
/// How long a given-up check is still counted as one a late answer might belong to.
const ASK_FORGET_MS: u64 = 60_000;
/// Milliseconds between looks at the settings file for a hand edit.
pub const PREFS_CHECK_MS: u64 = 5_000;
/// Milliseconds between prunes of the notifier's memory.
const PRUNE_MS: u64 = 60_000;
/// Most notices held at once; past it the oldest is sent without waiting.
const HELD_MAX: usize = 64;
/// Shown while a settings file that was read before cannot be read now.
pub const SETTINGS_KEPT: &str = "settings.json cannot be read: using the last good settings";
/// Shown while the settings file has never been read.
pub const SETTINGS_UNREAD: &str = "settings.json cannot be read: using the defaults";
/// Shown when Claude Code runs no ccworld hooks, so blocked sessions go unseen.
pub const NO_HOOKS: &str = "no hooks: run ccworld setup";

impl App {
    /// Polls `sources`, advances the fleet and closes a rename editor whose session ended.
    /// Returns the transitions and the pids found focused.
    fn poll_sessions(
        &mut self,
        sources: &mut Sources,
        now_ms: u64,
    ) -> (Vec<Transition>, BTreeSet<u32>) {
        sources.adopt_from(self.prefs.keeper.session_file.as_deref());
        let mut snap = sources.poll(now_ms);
        let focused = self.take_focused();
        snap.focused.clone_from(&focused);
        let before = debug::enabled(Level::Info).then(|| trace::states(&self.fleet, now_ms));
        let mut transitions = self.fleet.update(&snap);
        // An event stamped later than this tick, beyond a hook that wrote just after the clock was
        // read, was written before the wall clock stepped back: it is replay, which never
        // notifies (R17, R50).
        transitions.retain(|t| t.since_ms() <= now_ms.saturating_add(TICK_MS));
        let restarted = self.fleet.take_restarted();
        for (from, to) in &restarted {
            self.selection.follow(from, to);
            self.porthole_follow(from, to);
            for id in self.pending_switch.values_mut().filter(|id| *id == from) {
                id.clone_from(to);
            }
            if let Some(editor) = self.rename.as_mut().filter(|e| e.id == *from) {
                editor.id.clone_from(to);
            }
        }
        self.close_ended_rename();
        if let Some(before) = before {
            trace::report(
                &before,
                &trace::states(&self.fleet, now_ms),
                &snap,
                &restarted,
            );
        }
        trace::log_poll(&snap);
        (transitions, focused)
    }

    /// Applies `input` as [`App::handle`] does, but a key for an open rename editor first
    /// polls the sessions, once per tick, so an Enter in the tick that sees the editor's
    /// session end finds the editor closed and saves nothing (R43). The next tick takes
    /// that poll instead of making its own.
    pub fn handle_polled(
        &mut self,
        input: &Input,
        sources: &mut Sources,
        term: &mut dyn Terminal,
        now_ms: u64,
    ) {
        if matches!(input, Input::Key(_)) && self.rename.is_some() && self.polled.is_none() {
            self.polled = Some(self.poll_sessions(sources, now_ms));
        }
        self.handle(input, term, now_ms);
    }

    /// The jobs of a tick that are not about the sessions' own files: a hand edit of the
    /// settings, the keeper's answer and the token counts.
    fn poll_extras(&mut self, view: &FleetView, now_ms: u64) {
        self.reload_prefs(now_ms);
        let marked = mark(self.marks.as_ref(), Job::Keeper);
        self.poll_keeper(now_ms);
        drop(marked);
        let _mark = mark(self.marks.as_ref(), Job::Tokens);
        self.poll_tokens(now_ms);
        self.send_token_labels(view);
        self.refresh_usage(now_ms);
        self.refresh_watch(now_ms);
    }

    /// One tick at `now_ms`: polls `sources`, advances the fleet, holds new notices until a
    /// focus answer or [`HOLD_MS`] and sends those whose window is not focused, then presents a
    /// frame unless the picture is out of sight or the terminal is not reading. Fails only when
    /// a frame could not be written, which ends the app.
    pub fn tick(
        &mut self,
        sources: &mut Sources,
        term: &mut dyn Terminal,
        now_ms: u64,
    ) -> io::Result<()> {
        let mut timer =
            trace::FrameTimer::start_for(self.profile.is_some() || self.marks.is_some());
        let t_ms = self.animation_ms(now_ms);
        let (transitions, mut focused) = match self.polled.take() {
            Some(polled) => polled,
            None => self.poll_sessions(sources, now_ms),
        };
        // An answer that came after the early poll is held for the next poll's visits, but a
        // notice for that window must be dropped now (R50).
        focused.extend(self.focused.iter().copied());
        self.keep_names(now_ms);
        let view = self.fleet.view(now_ms);
        self.selection.ensure(&view);
        self.poll_extras(&view, now_ms);
        self.note_logbook(&view, sources.probe_failed(), now_ms);
        self.send_token_watch(sources);
        // `decide` runs even with notifications off so its once-only memory stays right.
        let decided = self.notifier.decide(&transitions, &view);
        let mut notices = self.with_unsent(decided, &view, term);
        if !self.prefs.notifications {
            notices.clear();
            self.held.clear();
        }
        let send = self.hold(notices, &focused, now_ms);
        let marked = mark(self.marks.as_ref(), Job::Focus);
        self.ask_focus(&view, term, now_ms);
        drop(marked);
        self.ask_visibility(term, now_ms);
        self.poll_porthole(term, now_ms);
        // Ahead of every way out of the tick: a hidden tab's title is the one that is read.
        term.set_title(&title(&view));
        timer.end(trace::Phase::Poll);

        self.send_notices(send, &view, term, now_ms);
        if self.sight.paused() {
            self.end_tick(&view, term, &timer, false);
            return Ok(());
        }
        if self.sight.take_resumed() {
            self.composer.settle();
        }
        if !self.reads(term, now_ms) {
            self.end_tick(&view, term, &timer, false);
            return Ok(());
        }
        let shown = self.draw(&view, term, (now_ms, t_ms), &mut timer);
        self.end_tick(&view, term, &timer, true);
        shown
    }

    /// Whether there is a terminal reading to draw for at `now_ms`. After a long stall the
    /// next picture places every ship where it belongs (docs/decisions/0190).
    fn reads(&mut self, term: &mut dyn Terminal, now_ms: u64) -> bool {
        let reading = term.keeping_up();
        if self.sight.read(reading, now_ms) {
            self.composer.settle();
        }
        reading
    }

    /// Logs a slow tick and tells the profiler about this one. A tick that was not `drawn`
    /// tells what the harbour looked like and that there was no picture to see.
    fn end_tick(
        &self,
        view: &FleetView,
        term: &dyn Terminal,
        timer: &trace::FrameTimer,
        drawn: bool,
    ) {
        timer.finish();
        if let Some(marks) = &self.marks {
            marks.end_tick(timer.phases().iter().sum());
        }
        self.count_frame(view, term, timer, drawn);
    }

    /// Tells the profiler about a frame, or, when none was `drawn`, that instead.
    fn count_frame(
        &self,
        view: &FleetView,
        term: &dyn Terminal,
        timer: &trace::FrameTimer,
        drawn: bool,
    ) {
        let Some(recorder) = &self.profile else {
            return;
        };
        recorder.tick(&Tick {
            view,
            size: term.size(),
            token_table: self.usage_open(),
            token_worker_busy: self.token_worker_busy(),
            drawn: drawn.then(|| (timer.phases(), term.last_present())),
        });
    }

    /// The animation's time at `now_ms`.
    ///
    /// The wall clock can step back (NTP, a manual change). Every time-driven layer is a
    /// function of this time, so a step back would move the whole sea phase in one frame, over
    /// the per-frame cell budget. The animation therefore advances by forward steps only: a
    /// backward step of any size is dropped and the animation carries on from the new reading
    /// at the normal rate, so it neither jumps nor waits for the clock to catch up.
    fn animation_ms(&mut self, now_ms: u64) -> u64 {
        let from = self.anim_at_ms.unwrap_or(self.started_ms);
        self.anim_ms += now_ms.saturating_sub(from);
        self.anim_at_ms = Some(now_ms);
        self.anim_ms
    }

    /// Picks up a hand edit of the settings file, looking at most every [`PREFS_CHECK_MS`].
    fn reload_prefs(&mut self, now_ms: u64) {
        if now_ms.saturating_sub(self.prefs_checked_ms) < PREFS_CHECK_MS {
            return;
        }
        let _mark = mark(self.marks.as_ref(), Job::Settings);
        self.prefs_checked_ms = now_ms;
        self.take_prefs_change();
    }

    /// Reads the settings file again if it changed, whenever it was last looked at.
    pub(crate) fn take_prefs_change(&mut self) {
        // What is in force stays so while the file cannot be read, a choice that could not be
        // saved included.
        if self.prefs_file.reload_if_changed() && self.prefs_file.problem().is_none() {
            let was = self.prefs.snow;
            self.prefs = self.prefs_file.prefs();
            if self.prefs.snow != was {
                self.composer.set_snow(self.prefs.snow);
            }
            if let Some(screen) = self.settings.as_mut() {
                screen.set_prefs(&self.prefs);
            }
        }
    }

    /// The top bar's words about a settings file that cannot be read.
    fn settings_notice(&self) -> Option<&'static str> {
        self.prefs_file.problem()?;
        Some(if self.prefs_file.has_read() {
            SETTINGS_KEPT
        } else {
            SETTINGS_UNREAD
        })
    }

    /// Persists renames `/clear` carried to a new id, marks the live sessions' renames seen on
    /// the first tick and then once an hour, and prunes the notifier once a minute, so neither
    /// grows over a day.
    fn keep_names(&mut self, now_ms: u64) {
        for (from, to) in self.fleet.take_carried() {
            if let Err(e) = self.names.carry(&from, &to, now_ms) {
                self.flash = Some((format!("could not save the name: {e}"), now_ms));
            }
        }
        let since = self.names_saved_ms.map(|t| now_ms.saturating_sub(t));
        if since.is_none_or(|s| s >= NAMES_SAVE_MS) {
            self.names_saved_ms = Some(now_ms);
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
            let Some(pid) = n.pid else {
                send.push(n);
                continue;
            };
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

    /// Asks whether the picture is out of sight when that question is due, and lets a pause
    /// nobody renewed end.
    fn ask_visibility(&mut self, term: &mut dyn Terminal, now_ms: u64) {
        if self.sight.check(now_ms) {
            term.request_visibility();
        }
    }

    /// Asks which windows have focus when a held notice needs the answer, or at most once per
    /// [`FOCUS_POLL_MS`] while a session, a ship or the keeper's, is Done or cut off. One check
    /// at a time: the next waits for the answer, or gives the check up after [`ASK_DEADLINE_MS`], since
    /// while remote control is down an answer may never come.
    fn ask_focus(&mut self, view: &FleetView, term: &mut dyn Terminal, now_ms: u64) {
        let age = |at: &u64| now_ms.saturating_sub(*at);
        self.asked.retain(|(_, at)| age(at) < ASK_FORGET_MS);
        if self
            .asked
            .back()
            .is_some_and(|(_, at)| age(at) < ASK_DEADLINE_MS)
        {
            return;
        }
        let since = self.last_focus_ask_ms.map(|t| now_ms.saturating_sub(t));
        let quiet = since.is_none_or(|s| s >= FOCUS_POLL_MS);
        let done: BTreeSet<u32> = view
            .sessions()
            .filter(|s| is_over(&s.activity))
            .map(|s| s.pid)
            .collect();
        let held: BTreeSet<u32> = self.held.iter().filter_map(|(n, _)| n.pid).collect();
        if held.is_empty() && (done.is_empty() || !quiet) {
            return;
        }
        let pids: Vec<u32> = held.union(&done).copied().collect();
        term.request_focused(&pids);
        self.asked.push_back((pids, now_ms));
        self.last_focus_ask_ms = Some(now_ms);
    }
}

/// A finished or cut-off turn not yet looked at, which looking at its window clears.
fn is_over(activity: &Activity) -> bool {
    matches!(
        activity,
        Activity::Done { .. }
            | Activity::CutOff { .. }
            | Activity::Background {
                agents: 0,
                seen: false,
                ..
            }
    )
}

/// The settings screen's note on the sea-ice row when `p` asks for a window the plan lacks;
/// nothing while usage is unknown.
fn no_five_hour_hint(view: &FleetView, p: &Prefs) -> Option<String> {
    let usage = view.usage.as_ref()?;
    (p.sea_ice == SeaIce::FiveHour && usage.five_hour.is_none())
        .then(|| "(no 5-hour limit)".to_owned())
}

/// Runs `app` until it quits, the terminal is `signalled`, `max_ticks` ticks have run, or a
/// frame cannot be presented.
/// Input is read until the next tick is due, and a tick falls due at once when a hidden picture
/// is in sight again; ticks fall [`TICK_MS`] apart on `clock`. A tick
/// that fell behind by more than a tick starts the count again from now, and so does a clock
/// that stepped back, so no wait is ever longer than a tick.
/// A key or paste is also drawn ahead of its tick, at once or one cap interval (50 ms, more in a
/// big window) after the last frame drawn that way (docs/decisions/0120); the ticks fall when
/// they did before. A key that finds a write under way is drawn once it has ended, and one
/// pressed while the terminal does not read as soon as it reads again. A snow with a layer at 10 frames a second also has a frame 100 ms after each
/// tick that moves the flakes only (docs/decisions/0123); a key's frame keeps the snow at the
/// moment last shown.
pub fn run(
    app: &mut App,
    sources: &mut Sources,
    term: &mut dyn Terminal,
    clock: &dyn Fn() -> u64,
    max_ticks: Option<u64>,
) -> io::Result<()> {
    let mut next = clock();
    let mut ticks = 0;
    let mut keys = KeyFrames::default();
    let mut snow = SnowFrames::default();
    loop {
        let now = clock();
        // The wall clock can step back (an NTP step after wake, a corrected clock).
        if next > now + TICK_MS {
            next = now;
        }
        let gap = key_frame_ms(term.size());
        let retry = keys.retry_ms(term);
        let wait = snow.cut(keys.cut(next.saturating_sub(now), now, gap, retry), now);
        let wait = app
            .porthole_wait(term, now)
            .map_or(wait, |due| wait.min(due));
        for input in term.poll_input(Duration::from_millis(wait)) {
            // A key for another session changes nothing here, and a frame drawn for it would
            // hold back the frame that shows what it did there.
            let typed = app.porthole_typing() && matches!(input, Input::Key(_));
            app.handle_polled(&input, sources, term, clock());
            if !(typed && app.porthole_typing()) {
                keys.note(&input);
            }
            // What was typed shows without waiting for the next tick.
            if app.take_echo() {
                keys.owe();
            }
        }
        if app.quit_requested() || term.signalled().is_some() {
            return Ok(());
        }
        let now = clock();
        app.porthole_read_soon(term, now);
        if app.sight.redraw_due() {
            next = now;
        }
        if now >= next {
            if app.late_snow == LateSnow::Draw
                && let Some(at) = snow.take_late(now)
            {
                app.snow_frame(term, at)?;
            }
            let ready = term.ready();
            app.tick(sources, term, now)?;
            // Otherwise the tick's frame was left out, and an owed key with it.
            if ready {
                keys.shown();
            }
            snow.after_tick(clock(), app.wants_snow_frames(term));
            next = if now - next > TICK_MS {
                now + TICK_MS
            } else {
                next + TICK_MS
            };
            ticks += 1;
            if max_ticks.is_some_and(|m| ticks >= m) {
                return Ok(());
            }
        } else if term.ready() && keys.due(now, gap) {
            app.redraw(term)?;
        } else if snow.due(now) {
            app.snow_frame(term, now)?;
        }
    }
}
