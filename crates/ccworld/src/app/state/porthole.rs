//! The porthole as the app holds it: which session it looks at, what that window showed last
//! and when to ask again. A closed porthole costs nothing: nothing is asked and nothing is
//! held.
//!
//! What was on the screen is never logged, saved or put in a message.
//!
//! Must not know: how a window is read, how the box is drawn.

use ccworld_term::{Frame, Key, ScreenText, Terminal};

use super::{App, hidden};
use crate::model::types::FleetView;
use crate::ui::porthole::{self, PortholeView};
use crate::ui::text::ship_label;

/// Milliseconds between reads of a screen that is changing: 5 a second.
const BUSY_MS: u64 = 200;
/// The longest wait between reads of a screen that does not change.
const QUIET_MS: u64 = 1_000;
/// How long a read may go unanswered before another is asked.
const GIVE_UP_MS: u64 = 3_000;
/// How much sooner than due a read is asked, so that a tick a few milliseconds early does
/// not wait for the next one.
const EARLY_MS: u64 = 50;

/// Said when this terminal has no way to another window.
pub(super) const CANNOT: &str = "this terminal cannot show a session's screen";
/// Said when the session is no longer running.
const ENDED: &str = "this session has ended";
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
}

impl App {
    /// Whether the porthole is open.
    pub fn porthole_open(&self) -> bool {
        self.porthole.is_some()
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
        });
    }

    fn close_porthole(&mut self, term: &mut dyn Terminal) {
        term.close_screen();
        self.porthole = None;
    }

    /// A key while the porthole is open.
    pub(super) fn handle_porthole(&mut self, key: Key, term: &mut dyn Terminal) {
        match key {
            Key::Esc | Key::Char('p' | 'q') => self.close_porthole(term),
            Key::CtrlC => self.quit = true,
            _ => {}
        }
    }

    /// What the window of `pid` showed.
    pub(super) fn porthole_screen(
        &mut self,
        pid: u32,
        result: &Result<ScreenText, &'static str>,
        now_ms: u64,
    ) {
        let open = self.porthole.as_mut();
        // An answer for a porthole since closed, or for a session since ended.
        let Some(open) = open.filter(|p| p.pid == pid && p.problem != Some(ENDED)) else {
            return;
        };
        open.asked_ms = None;
        open.answered_ms = now_ms;
        match result {
            Ok(screen) => {
                if open.screen.as_ref() == Some(screen) {
                    open.every_ms = (open.every_ms * 2).min(QUIET_MS);
                } else {
                    open.every_ms = BUSY_MS;
                    open.screen = Some(screen.clone());
                }
                open.problem = None;
            }
            Err(why) => {
                open.screen = None;
                open.problem = Some(why);
                open.every_ms = QUIET_MS;
            }
        }
    }

    /// The porthole's part of a tick: notes an ended session, and asks for the screen when it
    /// is due and somebody can see it.
    pub(crate) fn poll_porthole(&mut self, term: &mut dyn Terminal, now_ms: u64) {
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
            return;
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

    /// Follows a session whose process took the new id `to` in place of `from`.
    pub(crate) fn porthole_follow(&mut self, from: &str, to: &str) {
        if let Some(open) = self.porthole.as_mut().filter(|p| p.id == from) {
            to.clone_into(&mut open.id);
        }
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
            problem: open.problem,
        };
        porthole::draw(frame, &shown)
    }
}
