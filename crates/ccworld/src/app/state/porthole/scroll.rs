//! Scrolling in the open porthole: the box's own view moves over the rows of the screen it has
//! no room for, and past the screen's top the session is asked to scroll.
//!
//! How far a session really moved is not known: it is counted from what was asked, a page as
//! half the screen.
//!
//! Must not know: how a scroll is sent, how the box is drawn.

use ccworld_term::{Key, ScreenText, Scroll, Terminal};

use super::{BUSY_MS, Porthole};
use crate::ui::porthole::hidden_rows;

/// Where the box looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct View {
    /// Rows the box's view is above the bottom of the screen.
    pub(super) up: usize,
    /// Lines the session was asked up and not yet asked back down.
    deep: usize,
    /// Whether the session was scrolled and not yet sent to its live end.
    pub(super) moved: bool,
    /// Whether the last step up found nothing more that could be shown.
    pub(super) no_more: bool,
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
    /// Takes `step` over `screen`, of which the box has room for `shown` rows, and gives what
    /// is to be asked of the session, if anything.
    fn take(&mut self, step: Scroll, screen: &ScreenText, shown: usize) -> Option<Scroll> {
        let top = hidden_rows(screen, shown);
        self.up = self.up.min(top);
        self.no_more = false;
        let paged = matches!(step, Scroll::PageUp | Scroll::PageDown);
        let by = if paged { shown.max(2) - 1 } else { 1 };
        let lines = if paged { screen.rows.len() / 2 } else { 1 };
        match step {
            Scroll::LineUp | Scroll::PageUp => {
                if self.up < top {
                    self.up = (self.up + by).min(top);
                } else if screen.scrolls {
                    self.deep += lines;
                    self.moved = true;
                    return Some(step);
                } else {
                    self.no_more = true;
                }
                None
            }
            Scroll::LineDown | Scroll::PageDown => {
                if self.deep > 0 {
                    self.deep = self.deep.saturating_sub(lines);
                } else if self.up > 0 {
                    self.up = self.up.saturating_sub(by);
                    return None;
                }
                // Also at the count's end: the session may have moved further than counted.
                (self.moved && screen.scrolls).then_some(step)
            }
            Scroll::End => {
                let moved = self.moved;
                *self = View::default();
                moved.then_some(step)
            }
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
            term.scroll_screen(self.pid, screen.window, ask);
        }
    }

    /// Puts the view, and a session scrolled from here, back to the live end.
    pub(super) fn go_live(&mut self, term: &mut dyn Terminal) {
        let view = std::mem::take(&mut self.view);
        if let Some(screen) = self.screen.as_ref().filter(|_| view.moved) {
            term.scroll_screen(self.pid, screen.window, Scroll::End);
        }
    }
}
