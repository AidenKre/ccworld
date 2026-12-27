//! Scrolling in the open porthole: the box's own view moves over the rows of the screen it has
//! no room for, and past the screen's top the session is asked to scroll.
//!
//! How far a session moved for a step is not known, so nothing is counted: a step down goes to
//! the session until a screen read after one shows that it did not move, which is its live
//! end. A session that also changes by itself can never show that, so while it does, a step
//! down moves the view as well.
//!
//! Must not know: how a scroll is sent, how the box is drawn, what a screen says.

use ccworld_term::{Key, PaneCell, ScreenText, Scroll, Terminal};

use super::{BUSY_MS, Porthole};
use crate::ui::porthole::hidden_rows;

/// Where the session has been taken, as far as is known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Session {
    /// Not scrolled from here, or sent back to its live end since.
    #[default]
    Unmoved,
    /// Scrolled, and possibly still away from its live end.
    Away,
    /// Scrolled, and seen to stand still under a step down: at its live end.
    AtEnd,
}

/// Where the box looks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct View {
    /// Rows the box's view is above the bottom of the screen.
    pub(super) up: usize,
    session: Session,
    /// Whether the last step up found nothing more that could be shown.
    pub(super) no_more: bool,
    /// Whether the screen last changed with no step to account for it.
    restless: bool,
    /// The ticket of a step down not yet judged, and the screen it was made over.
    proving: Option<(u64, Vec<Vec<PaneCell>>)>,
    /// The tickets of the latest step and of the latest step up.
    last: u64,
    last_up: u64,
}

/// The part of a screen that moves with a scroll: its top half. Under it are a fullscreen
/// program's spinner and prompt, which change on their own.
fn body(rows: &[Vec<PaneCell>]) -> &[Vec<PaneCell>] {
    rows.get(..(rows.len() / 2).max(1)).unwrap_or(rows)
}

/// The scroll a key stands for while looking.
pub(super) fn step_of(key: Key) -> Option<Scroll> {
    Some(match key {
        Key::Up | Key::Char('k') => Scroll::LineUp,
        Key::Down | Key::Char('j') => Scroll::LineDown,
        Key::PageUp => Scroll::PageUp,
        Key::PageDown => Scroll::PageDown,
        Key::End | Key::Char('G') => Scroll::End,
        _ => return None,
    })
}

impl View {
    /// Whether the session was scrolled and is owed its live end.
    pub(super) fn moved(&self) -> bool {
        self.session != Session::Unmoved
    }

    /// Takes `step` over `screen`, of which the box has room for `shown` rows, and gives what
    /// is to be asked of the session, if anything.
    fn take(&mut self, step: Scroll, screen: &ScreenText, shown: usize) -> Option<Scroll> {
        let top = hidden_rows(screen, shown);
        self.up = self.up.min(top);
        self.no_more = false;
        let paged = matches!(step, Scroll::PageUp | Scroll::PageDown);
        let by = if paged { shown.max(2) - 1 } else { 1 };
        match step {
            Scroll::LineUp | Scroll::PageUp => {
                if self.up < top {
                    self.up = (self.up + by).min(top);
                } else if screen.scrolls {
                    return Some(step);
                } else {
                    self.no_more = true;
                }
                None
            }
            Scroll::LineDown | Scroll::PageDown => {
                let session = self.moved() && screen.scrolls;
                let view_alone = !session || (self.session == Session::AtEnd && self.up > 0);
                if view_alone || self.restless {
                    self.up = self.up.saturating_sub(by);
                }
                // At the view's bottom too: the end may have been misjudged.
                (!view_alone).then_some(step)
            }
            Scroll::End => {
                let moved = self.moved();
                *self = View {
                    last: self.last,
                    ..View::default()
                };
                moved.then_some(step)
            }
        }
    }

    /// Notes that `step` was asked of the session under `ticket`, over `screen`.
    fn sent(&mut self, step: Scroll, ticket: u64, screen: &ScreenText) {
        self.last = ticket;
        match step {
            Scroll::LineUp | Scroll::PageUp => {
                (self.session, self.proving, self.last_up) = (Session::Away, None, ticket);
            }
            // Over a screen that does not show the last step up yet, an unchanged one would
            // only say that the two undid each other. The oldest step is the one judged, so
            // that steps in a stream do not put the answer off.
            Scroll::LineDown | Scroll::PageDown
                if self.proving.is_none() && screen.after >= self.last_up =>
            {
                self.proving = Some((ticket, body(&screen.rows).to_vec()));
            }
            Scroll::LineDown | Scroll::PageDown | Scroll::End => {}
        }
    }

    /// What a read says, `before` being the screen held until now.
    pub(super) fn read(&mut self, before: &ScreenText, now: &ScreenText) {
        // With every step already shown before, a change is the session's own.
        if before.after >= self.last {
            self.restless = body(&before.rows) != body(&now.rows);
        }
        if let Some((_, rows)) = self.proving.take_if(|(ticket, _)| now.after >= *ticket) {
            self.session = if rows == body(&now.rows) {
                Session::AtEnd
            } else {
                Session::Away
            };
        }
    }
}

impl Porthole {
    /// A scroll key while looking; nothing happens without a screen to scroll.
    pub(super) fn scroll(&mut self, step: Scroll, shown: usize, term: &mut dyn Terminal) {
        let Some(screen) = self.screen.as_ref() else {
            return;
        };
        if let Some(ask) = self.view.take(step, screen, shown) {
            self.every_ms = BUSY_MS;
            let ticket = term.scroll_screen(self.pid, screen.window, ask);
            self.view.sent(ask, ticket, screen);
        }
    }

    /// Puts the view, and a session scrolled from here, back to the live end.
    pub(super) fn go_live(&mut self, term: &mut dyn Terminal) {
        let view = std::mem::take(&mut self.view);
        self.view.last = view.last;
        if let Some(screen) = self.screen.as_ref().filter(|_| view.moved()) {
            self.view.last = term.scroll_screen(self.pid, screen.window, Scroll::End);
        }
    }
}
