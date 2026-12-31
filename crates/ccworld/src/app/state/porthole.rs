//! The porthole as the app holds it: which session it looks at, what that window showed last,
//! when to ask again, and whether keys go there.
//!
//! Keys go to the session only between `i` and whatever ends typing. Anything that ends it
//! without the person asking leaves it [`Typing::Stopped`], where every key but Esc is
//! swallowed: the rest of a sentence must not act as ccworld's commands. A closed porthole
//! costs nothing: nothing is asked and nothing is held.
//!
//! A session scrolled from here is sent back to its live end when typing starts and when the
//! box goes out of sight; the terminal does the same when the window is forgotten.
//!
//! What was on the screen is never logged, saved or put in a message.
//!
//! Must not know: how a window is read or typed into, how the box is drawn.

use ccworld_term::{Frame, Input, Key, ScreenText, Terminal, Typed};

use super::{App, hidden};
use crate::app::run::TICK_MS;
use crate::model::types::FleetView;
use crate::ui::compose::{Fit, fit};
use crate::ui::porthole::{self, Keys, PortholeView};
use crate::ui::text::ship_label;

mod mouse;
mod scroll;

/// Milliseconds between reads of a screen that is changing: 12 a second. Less than a tick, so
/// these reads are asked between ticks ([`App::porthole_wait`]).
const BUSY_MS: u64 = 80;
/// The longest wait between reads of a screen that does not change.
const QUIET_MS: u64 = 1_000;
/// The same while typing, where what is shown is being answered.
const TYPING_QUIET_MS: u64 = 400;
/// How long a read may go unanswered before another is asked.
const GIVE_UP_MS: u64 = 3_000;
/// How much sooner than due a read is asked, so that a tick a few milliseconds early does
/// not wait for the next one.
const EARLY_MS: u64 = 50;

/// Said when this terminal has no way to another window.
pub(super) const CANNOT: &str = "this terminal cannot show a session's screen";
/// Said when the session is no longer running.
const ENDED: &str = "this session has ended";
/// Said when typing ends because the box no longer fits.
const TOO_SMALL: &str = "the window got too small";
/// Said when typing ends because nobody can see the box.
const UNSEEN: &str = "ccworld went out of sight";
/// Said when a paste cannot be sent whole.
const BAD_PASTE: &str = "that paste is too long to send";

/// Whether keys go to the session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Typing {
    Off,
    /// To the window of this number, the one whose screen was shown when typing began.
    On(u64),
    Stopped(&'static str),
}

/// The open porthole.
pub(crate) struct Porthole {
    /// The session looked at.
    pub(super) id: String,
    pid: u32,
    screen: Option<ScreenText>,
    /// Why there is no screen.
    problem: Option<&'static str>,
    /// When the read now under way was asked.
    asked_ms: Option<u64>,
    /// When the last answer came.
    answered_ms: u64,
    /// How long to leave the screen before reading it again.
    every_ms: u64,
    typing: Typing,
    /// Where the box looks.
    view: scroll::View,
    /// The mouse button down on the session's screen.
    held: mouse::Held,
    /// What the box shows has changed and is owed a frame.
    echo: bool,
}

impl App {
    /// Whether the porthole is open.
    pub fn porthole_open(&self) -> bool {
        self.porthole.is_some()
    }

    /// Whether keys go to a session.
    pub fn porthole_typing(&self) -> bool {
        self.porthole
            .as_ref()
            .is_some_and(|p| matches!(p.typing, Typing::On(_)))
    }

    /// Opens the porthole on the selected session, if there is one with a process.
    pub(super) fn open_porthole(
        &mut self,
        selected: Option<String>,
        term: &mut dyn Terminal,
        now_ms: u64,
    ) {
        let Some((id, pid)) = selected.and_then(|id| self.fleet.pid_of(&id).map(|pid| (id, pid)))
        else {
            return;
        };
        let can = term.reaches_screens();
        if can {
            term.request_screen(pid);
        }
        self.porthole = Some(Porthole {
            id,
            pid,
            screen: None,
            problem: (!can).then_some(CANNOT),
            asked_ms: can.then_some(now_ms),
            answered_ms: now_ms,
            every_ms: BUSY_MS,
            typing: Typing::Off,
            view: scroll::View::default(),
            held: None,
            echo: false,
        });
    }

    fn close_porthole(&mut self, term: &mut dyn Terminal) {
        term.set_typing(false);
        term.close_screen();
        self.porthole = None;
    }

    /// Ends typing, if it is on, for a reason the person did not choose.
    pub(super) fn halt_typing(&mut self, why: &'static str, term: &mut dyn Terminal) {
        if !self.porthole_typing() {
            return;
        }
        term.set_typing(false);
        if let Some(open) = self.porthole.as_mut() {
            open.typing = Typing::Stopped(why);
        }
    }

    /// A key while the porthole is open and keys are not going to the session.
    pub(super) fn handle_porthole(&mut self, key: Key, term: &mut dyn Terminal, now_ms: u64) {
        let shown = porthole::rows_shown(term.size().1);
        let unseen = self.sight.paused();
        let Some(open) = self.porthole.as_mut() else {
            return;
        };
        match (open.typing, key) {
            (Typing::Stopped(_), Key::Esc) => open.typing = Typing::Off,
            (Typing::Stopped(_), _) => {}
            (_, Key::Esc | Key::Char('p' | 'q')) => self.close_porthole(term),
            (_, Key::CtrlC) => self.quit = true,
            (_, Key::Enter) => self.go_from_porthole(term, now_ms),
            (_, Key::Char('i')) => {
                if let Some(window) = open.screen.as_ref().map(|s| s.window)
                    && !unseen
                {
                    open.go_live(term);
                    open.held = None;
                    open.typing = Typing::On(window);
                    term.set_typing(true);
                }
            }
            (_, key) => {
                if let Some(step) = scroll::step_of(key) {
                    open.scroll(step, shown, term);
                }
            }
        }
    }

    /// Enter while looking: closes the box and does what Enter on the map does for the session
    /// looked at. Nothing once that has ended: the box says so, and stays.
    fn go_from_porthole(&mut self, term: &mut dyn Terminal, now_ms: u64) {
        let Some((id, pid)) = self.porthole.as_ref().map(|p| (p.id.clone(), p.pid)) else {
            return;
        };
        if self.fleet.pid_of(&id) != Some(pid) {
            return;
        }
        self.close_porthole(term);
        // Opened from the lighthouse, which is still the selection.
        if self.selection.on_lighthouse() {
            self.open_keeper(now_ms);
        } else {
            self.switch(id, pid, term);
        }
    }

    /// A key while typing: Ctrl-] ends it, every other key is the session's.
    pub(super) fn type_key(&mut self, key: Key, term: &mut dyn Terminal) {
        if hidden(term) {
            return self.halt_typing(TOO_SMALL, term);
        }
        let Some(open) = self.porthole.as_mut() else {
            return;
        };
        let Typing::On(window) = open.typing else {
            return;
        };
        if key == Key::Ctrl(']') {
            open.typing = Typing::Off;
            term.set_typing(false);
        } else {
            open.every_ms = BUSY_MS;
            // Typing is seen at the bottom, as in a terminal.
            open.echo |= std::mem::take(&mut open.view.up) > 0;
            term.send_typed(open.pid, window, Typed::Key(key));
        }
    }

    /// A paste that began while typing. One that arrives after typing ended goes nowhere.
    fn type_paste(&mut self, paste: Option<&Typed>, term: &mut dyn Terminal) {
        if !self.porthole_typing() {
            return;
        }
        let Some(paste) = paste else {
            return self.halt_typing(BAD_PASTE, term);
        };
        if hidden(term) {
            return self.halt_typing(TOO_SMALL, term);
        }
        if let Some(open) = self.porthole.as_mut()
            && let Typing::On(window) = open.typing
        {
            open.every_ms = BUSY_MS;
            term.send_typed(open.pid, window, paste.clone());
        }
    }

    /// An input that is the porthole's alone, or a resize, which may end its typing.
    pub(super) fn porthole_input(&mut self, input: &Input, term: &mut dyn Terminal, now_ms: u64) {
        match input {
            Input::WholePaste(paste) => self.type_paste(paste.as_ref(), term),
            Input::Mouse(mouse) => self.type_mouse(*mouse, term),
            Input::Screen { pid, result } => self.porthole_screen(*pid, result, term, now_ms),
            Input::SendFailed { pid, why } => self.porthole_not_sent(*pid, why, term),
            Input::Resize { cols, rows } if fit(*cols, *rows) == Fit::TooSmall => {
                self.halt_typing(TOO_SMALL, term);
            }
            _ => {}
        }
    }

    /// What the window of `pid` showed.
    fn porthole_screen(
        &mut self,
        pid: u32,
        result: &Result<ScreenText, &'static str>,
        term: &mut dyn Terminal,
        now_ms: u64,
    ) {
        let open = self.porthole.as_mut();
        // An answer for a porthole since closed, or for a session since ended.
        let Some(open) = open.filter(|p| p.pid == pid && p.problem != Some(ENDED)) else {
            return;
        };
        open.asked_ms = None;
        open.answered_ms = now_ms;
        let stop = match result {
            Ok(screen) => {
                let quiet = if matches!(open.typing, Typing::On(_)) {
                    TYPING_QUIET_MS
                } else {
                    QUIET_MS
                };
                // The stamp alone does not make another picture.
                let changed = open.screen.as_ref().is_none_or(|held| {
                    (
                        &held.rows,
                        &held.images,
                        held.cursor,
                        held.window,
                        held.scrolls,
                    ) != (
                        &screen.rows,
                        &screen.images,
                        screen.cursor,
                        screen.window,
                        screen.scrolls,
                    )
                });
                match open.screen.as_ref() {
                    // Another binding of the window never scrolled what this one shows.
                    Some(held) if held.window != screen.window => {
                        open.view = scroll::View::default();
                    }
                    Some(held) => open.view.read(held, screen),
                    None => {}
                }
                open.screen = Some(screen.clone());
                if changed {
                    open.every_ms = BUSY_MS;
                    open.echo = true;
                } else {
                    open.every_ms = (open.every_ms * 2).min(quiet);
                }
                open.problem = None;
                // Another window than the one typing began in.
                let moved = matches!(open.typing, Typing::On(w) if w != screen.window);
                moved.then_some(ccworld_term::porthole::MOVED)
            }
            Err(why) => {
                open.screen = None;
                open.view = scroll::View::default();
                open.problem = Some(why);
                open.every_ms = QUIET_MS;
                Some(*why)
            }
        };
        if let Some(why) = stop {
            self.halt_typing(why, term);
        }
    }

    /// A key or paste for `pid` was not sent.
    fn porthole_not_sent(&mut self, pid: u32, why: &'static str, term: &mut dyn Terminal) {
        if self.porthole.as_ref().is_none_or(|p| p.pid != pid) {
            return;
        }
        self.halt_typing(why, term);
        // The window is no longer bound, so what was shown cannot be typed at again.
        if let Some(open) = self.porthole.as_mut() {
            open.screen = None;
            open.view = scroll::View::default();
            open.every_ms = BUSY_MS;
        }
    }

    /// Ends typing, and any scroll, when the picture has just gone out of sight: the person
    /// may be on their way to the session's own window.
    pub(super) fn porthole_check_sight(&mut self, term: &mut dyn Terminal) {
        if self.sight.paused() {
            self.halt_typing(UNSEEN, term);
            if let Some(open) = self.porthole.as_mut() {
                open.go_live(term);
            }
        }
    }

    /// The porthole's part of a tick: notes an ended session, and asks for the screen when it
    /// is due and somebody can see it.
    pub(crate) fn poll_porthole(&mut self, term: &mut dyn Terminal, now_ms: u64) {
        self.porthole_check_sight(term);
        // What is shown by now is too old to answer.
        if self.sight.stale(now_ms) {
            self.halt_typing(UNSEEN, term);
        }
        if hidden(term) {
            self.halt_typing(TOO_SMALL, term);
            if let Some(open) = self.porthole.as_mut() {
                open.go_live(term);
            }
        }
        let unseen = self.sight.paused() || hidden(term) || !term.keeping_up();
        let Some(open) = self.porthole.as_mut() else {
            return;
        };
        if open.problem == Some(ENDED) || open.problem == Some(CANNOT) {
            return;
        }
        if self.fleet.pid_of(&open.id) != Some(open.pid) {
            open.screen = None;
            open.problem = Some(ENDED);
            term.close_screen();
            return self.halt_typing(ENDED, term);
        }
        let waiting = open
            .asked_ms
            .is_some_and(|at| now_ms.abs_diff(at) < GIVE_UP_MS);
        let due = now_ms.abs_diff(open.answered_ms) + EARLY_MS >= open.every_ms;
        if !unseen && !waiting && due {
            open.asked_ms = Some(now_ms);
            term.request_screen(open.pid);
        }
    }

    /// Milliseconds until a screen that is changing is to be read again, between the ticks;
    /// `None` when the next tick is soon enough, or nobody could see what was read. A screen
    /// that stays the same is read ever more seldom, and soon by the ticks alone.
    pub(crate) fn porthole_wait(&self, term: &mut dyn Terminal, now_ms: u64) -> Option<u64> {
        let open = self.porthole.as_ref()?;
        let soon = open.every_ms < TICK_MS && open.asked_ms.is_none() && open.problem.is_none();
        if !soon
            || self.sight.paused()
            || hidden(term)
            || !term.keeping_up()
            || self.fleet.pid_of(&open.id) != Some(open.pid)
        {
            return None;
        }
        Some(
            open.every_ms
                .saturating_sub(now_ms.abs_diff(open.answered_ms)),
        )
    }

    /// Asks for the screen if [`App::porthole_wait`] says it is due now.
    pub(crate) fn porthole_read_soon(&mut self, term: &mut dyn Terminal, now_ms: u64) {
        if self.porthole_wait(term, now_ms) != Some(0) {
            return;
        }
        if let Some(open) = self.porthole.as_mut() {
            open.asked_ms = Some(now_ms);
            term.request_screen(open.pid);
        }
    }

    /// Follows a session whose process took the new id `to` in place of `from`.
    pub(crate) fn porthole_follow(&mut self, from: &str, to: &str) {
        if let Some(open) = self.porthole.as_mut().filter(|p| p.id == from) {
            to.clone_into(&mut open.id);
        }
    }

    /// Whether what was typed has shown since the last call.
    pub(crate) fn take_echo(&mut self) -> bool {
        self.porthole
            .as_mut()
            .is_some_and(|p| std::mem::take(&mut p.echo))
    }

    /// Draws the porthole over `frame` if it is open.
    pub(crate) fn draw_porthole(
        &mut self,
        frame: &mut Frame,
        view: &FleetView,
        now_ms: u64,
    ) -> Option<(u16, u16, u16, u16)> {
        let open = self.porthole.as_ref()?;
        let session = view.session(&open.id);
        let (name, state) = match session {
            Some(s) => {
                let label = ship_label(s, now_ms);
                let mut parts = label.into_iter().map(|seg| seg.0);
                let name = parts.next().unwrap_or_default();
                (name, parts.collect::<String>().trim().to_owned())
            }
            None => (
                self.fleet.name_of(&open.id).unwrap_or_default(),
                String::new(),
            ),
        };
        let shown = PortholeView {
            name: &name,
            state: &state,
            screen: open.screen.as_ref(),
            up: open.view.up,
            moved: open.view.moved() || open.view.up > 0,
            no_more: open.view.no_more,
            problem: open.problem,
            keys: match open.typing {
                Typing::Off => Keys::Look,
                Typing::On(_) => Keys::Type,
                Typing::Stopped(why) => Keys::Stopped(why),
            },
        };
        porthole::draw(frame, &shown)
    }
}
