//! The mouse while typing: a click in the box is the session\'s, at the cell of its window that
//! is shown there, and the wheel scrolls as it does while looking.
//!
//! Must not know: how a click is sent, how the box is drawn.

use ccworld_term::{Mouse, MouseAction, Scroll, Terminal, Typed};

use super::{App, BUSY_MS, TOO_SMALL, Typing, hidden};
use crate::ui::porthole::{cell_at, rows_shown};

/// A button that went down on the session\'s screen and has not come up: its number and cell.
pub(super) type Held = Option<(u8, (u16, u16))>;

impl App {
    /// Something the mouse did. Nothing is done with it unless keys go to the session.
    pub(super) fn type_mouse(&mut self, mouse: Mouse, term: &mut dyn Terminal) {
        if !self.porthole_typing() {
            return;
        }
        if hidden(term) {
            return self.halt_typing(TOO_SMALL, term);
        }
        let size = term.size();
        let Some(open) = self.porthole.as_mut() else {
            return;
        };
        let Typing::On(window) = open.typing else {
            return;
        };
        let cell = open
            .screen
            .as_ref()
            .and_then(|s| cell_at(size, s, open.view.up, mouse.at));
        let (at, button, pressed) = match mouse.action {
            MouseAction::WheelUp | MouseAction::WheelDown => {
                let step = if mouse.action == MouseAction::WheelUp {
                    Scroll::LineUp
                } else {
                    Scroll::LineDown
                };
                open.scroll(step, rows_shown(size.1), term);
                // The box\'s own view may have moved, with no screen to bring the frame.
                open.echo = true;
                return;
            }
            MouseAction::Press(button) => {
                let Some(at) = cell else { return };
                open.held = Some((button & 3, at));
                (at, button, true)
            }
            // A button that went down on the screen comes up there too, or the program would
            // hold it down for good.
            MouseAction::Release(button) => {
                let Some((_, down)) = open.held.take_if(|held| held.0 == button & 3) else {
                    return;
                };
                (cell.unwrap_or(down), button, false)
            }
        };
        open.every_ms = BUSY_MS;
        let click = Typed::Click {
            at,
            button,
            pressed,
        };
        term.send_typed(open.pid, window, click);
    }
}
