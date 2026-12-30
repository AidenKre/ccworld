//! What the oracle says about the settings screen and the rename prompt: which of them is open,
//! what each key does there (R43), the settings the person has chosen, whether a rename was
//! saved, and whether a key must make the app quit.
//!
//! Must not know: files, the app or the screen. While either is open the picture is covered, so
//! the oracle says nothing about the ships until it closes.

use ccworld::prefs::SeaIce;
use ccworld::ui::compose::{Fit, fit};
use ccworld_term::Key;

use super::{Oracle, SLOTS};
use crate::steps::Step;

/// What the person is looking at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Screen {
    /// The picture, with no dialog.
    Map,
    /// The settings screen, on this row.
    Settings(u8),
    /// The rename prompt of the session in this slot (a stray's is `SLOTS` plus its number),
    /// and whether a key changed its text.
    Rename { slot: usize, edited: bool },
    /// The rename prompt of a session that has left: the app closes it on its next look at the
    /// sessions, within this many ticks, and a key meanwhile may go either way.
    Closing(u32),
}

/// The settings the person has chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Prefs {
    /// Which limit the sea ice follows.
    pub(super) sea_ice: SeaIce,
    /// The share of the limit used, in percent, at which the sea ice starts to form.
    pub(super) ice_start: u8,
    /// Whether notifications are sent.
    pub(super) notifications: bool,
    /// Whether the keeper's safety is on.
    pub(super) safety: bool,
}

impl Prefs {
    /// What a fresh install has.
    pub(super) fn new() -> Prefs {
        Prefs {
            sea_ice: SeaIce::Auto,
            ice_start: 75,
            notifications: true,
            safety: true,
        }
    }

    /// The settings screen's row `row` changed forward or back (spec R43: sea ice cycles
    /// auto, 5-hour, 7-day; the ice start steps by 5 through 0 to 95 and wraps; notifications
    /// and the keeper's safety flip).
    fn change(&mut self, row: u8, forward: bool) {
        match row {
            0 => {
                self.sea_ice = match (self.sea_ice, forward) {
                    (SeaIce::Auto, true) | (SeaIce::SevenDay, false) => SeaIce::FiveHour,
                    (SeaIce::FiveHour, true) | (SeaIce::Auto, false) => SeaIce::SevenDay,
                    (SeaIce::SevenDay, true) | (SeaIce::FiveHour, false) => SeaIce::Auto,
                };
            }
            1 => {
                let at = u16::from(self.ice_start);
                let next = if forward {
                    (at / 5 + 1) * 5
                } else if at == 0 {
                    95
                } else {
                    (at.div_ceil(5) - 1) * 5
                };
                self.ice_start = u8::try_from(next).ok().filter(|n| *n <= 95).unwrap_or(0);
            }
            2 => self.notifications = !self.notifications,
            _ => self.safety = !self.safety,
        }
    }
}

/// Rows on the settings screen.
const ROWS: u8 = 4;

impl Oracle {
    /// Whether a dialog covers the picture, so that the screen shows no labels.
    pub(super) fn covered(&self) -> bool {
        !matches!(self.screen, Some(Screen::Map))
    }

    /// What the files must hold: the settings chosen. No rename may be on disk while this is
    /// `Some`, since saving one ends the oracle's say on the dialogs; `None` when the dialogs are
    /// beyond the oracle.
    pub(crate) fn persisted(&self) -> Option<(SeaIce, bool)> {
        self.screen?;
        Some((self.prefs.sea_ice, self.prefs.notifications))
    }

    /// Whether the settings file must have the keeper's safety on, while [`Self::persisted`]
    /// speaks for the files.
    pub(crate) fn persisted_safety(&self) -> bool {
        self.prefs.safety
    }

    /// Where the settings file must have the sea ice start, while [`Self::persisted`] speaks
    /// for the files.
    pub(crate) fn persisted_ice_start(&self) -> u8 {
        self.prefs.ice_start
    }

    /// Whether the app must have been asked to quit by `step`, as the keys of the open screen
    /// say: `Some(true)` or `Some(false)`; `None` when the screen is beyond the oracle or the
    /// step is no key.
    pub(crate) fn expects_quit(&self, step: &Step) -> Option<bool> {
        let Step::Press(key) = step else { return None };
        let screen = self.screen?;
        // Whatever is open is not drawn in a window too small, so only `q` and Ctrl-C act (R30).
        if self.hidden() {
            return Some(matches!(key, Key::Char('q') | Key::CtrlC));
        }
        Some(match screen {
            Screen::Map => matches!(key, Key::Char('q') | Key::CtrlC),
            Screen::Settings(_) => *key == Key::CtrlC,
            Screen::Rename { .. } => false,
            Screen::Closing(_) => return None,
        })
    }

    /// Whether the window is too small for the picture, so that only the size message is drawn.
    fn hidden(&self) -> bool {
        fit(self.size.0, self.size.1) == Fit::TooSmall
    }

    /// A key was pressed. It moves the selection, opens a dialog, edits one or closes one.
    pub(super) fn press(&mut self, key: Key) {
        let Some(screen) = self.screen else {
            return self.lose_dialogs();
        };
        if self.reading > 0 {
            return self.lose_dialogs();
        }
        // Nothing is drawn but the size message in a window too small, so no key reaches the
        // picture or a dialog, and a dialog keeps its state (R30).
        if self.hidden() {
            return;
        }
        match screen {
            Screen::Map => self.press_on_map(key),
            Screen::Settings(row) => match key {
                Key::Esc | Key::Char('s' | 'q') => self.screen = Some(Screen::Map),
                Key::Char('j') | Key::Down => {
                    self.screen = Some(Screen::Settings((row + 1) % ROWS));
                }
                Key::Char('k') | Key::Up => {
                    self.screen = Some(Screen::Settings((row + ROWS - 1) % ROWS));
                }
                Key::Char('h') | Key::Left => self.prefs.change(row, false),
                Key::Char('l' | ' ') | Key::Right | Key::Enter => self.prefs.change(row, true),
                _ => {}
            },
            Screen::Rename { slot, edited } => match key {
                Key::Enter if edited => self.lose_dialogs(),
                Key::Enter | Key::Esc | Key::CtrlC => self.screen = Some(Screen::Map),
                Key::Backspace => self.screen = Some(Screen::Rename { slot, edited: true }),
                Key::Char(c) if !c.is_control() => {
                    self.screen = Some(Screen::Rename { slot, edited: true });
                }
                _ => {}
            },
            // Whether the prompt is still there, and so what the key does, is not said.
            Screen::Closing(_) => self.lose_dialogs(),
        }
    }

    /// A key on the picture with no dialog.
    fn press_on_map(&mut self, key: Key) {
        match key {
            Key::Tab
            | Key::BackTab
            | Key::Up
            | Key::Down
            | Key::Left
            | Key::Right
            | Key::Char('h' | 'j' | 'k' | 'l') => self.moved = true,
            Key::Char('s') => self.screen = Some(Screen::Settings(0)),
            Key::Char('r') => self.open_rename(),
            // A switch to the window marks a finished session visited.
            Key::Enter => self.lose("a key switched to a session's window"),
            Key::Char(_)
            | Key::CtrlC
            | Key::Esc
            | Key::Backspace
            | Key::PageUp
            | Key::PageDown
            | Key::End
            | Key::Ctrl(_)
            | Key::Held(..) => {}
        }
    }

    /// `r`: the prompt opens for the selected session. With no session there is nothing to
    /// rename; with one that is settled it is that one; with more, which is selected is not said.
    fn open_rename(&mut self) {
        let mut live = self
            .slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.m.is_some())
            .map(|(i, s)| (i, s.wait))
            .chain(
                self.strays
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.there)
                    .map(|(n, s)| (SLOTS + n, s.wait)),
            );
        match (live.next(), live.next()) {
            (None, _) if self.ghosts.is_empty() => {}
            (Some((slot, 0)), None) if self.ghosts.is_empty() && self.wait == 0 => {
                self.screen = Some(Screen::Rename {
                    slot,
                    edited: false,
                });
            }
            _ => self.lose_dialogs(),
        }
    }

    /// What a dialog may have done is beyond the oracle from here on.
    pub(super) fn lose_dialogs(&mut self) {
        self.screen = None;
        self.lose("a key may have opened a dialog or the rename prompt");
    }

    /// The session in `slot` (a stray's is `SLOTS` plus its number) leaves, so that a rename
    /// prompt open for it is closed by the app within `ticks`.
    pub(super) fn ended(&mut self, slot: usize, ticks: u32) {
        if matches!(self.screen, Some(Screen::Rename { slot: s, .. }) if s == slot) {
            self.screen = Some(Screen::Closing(ticks));
        }
    }

    /// Raw bytes arrive: any that could be a key of an open dialog, or that open one, make the
    /// screen beyond the oracle.
    pub(super) fn bytes_may_press(&mut self, bytes: &[u8]) {
        let keys: &[u8] = if self.screen == Some(Screen::Map) {
            b"qrsu\r\n\x03"
        } else {
            // Any byte may be a key of an open dialog, and mode reports and the like are bytes too.
            &[]
        };
        let any = self.screen != Some(Screen::Map) && !bytes.is_empty();
        // An ESC that starts no sequence is the Esc key, or the Alt of the key after it.
        let esc = bytes.iter().enumerate().any(|(i, b)| {
            *b == 0x1b && !matches!(bytes.get(i + 1), Some(b'[' | b'O' | b']' | b'P'))
        });
        if any || esc || unfinished(bytes) || bytes.iter().any(|b| keys.contains(b)) {
            self.screen = None;
            self.lose("raw bytes may have pressed a dialog key or clicked a notice");
        }
    }

    /// One tick passed: a closing prompt gets closer to closed.
    pub(super) fn age_screen(&mut self) {
        self.reading = self.reading.saturating_sub(1);
        if let Some(Screen::Closing(n)) = self.screen {
            self.screen = Some(if n <= 1 {
                Screen::Map
            } else {
                Screen::Closing(n - 1)
            });
        }
    }
}

/// Whether `bytes` end inside an escape sequence, so that the keys after them are read as part of it
/// (`ESC [` then `s` is the control sequence "save cursor", not the key `s`).
fn unfinished(bytes: &[u8]) -> bool {
    let Some(at) = bytes.iter().rposition(|b| *b == 0x1b) else {
        return false;
    };
    match bytes.get(at + 1..).unwrap_or_default() {
        [b'[', rest @ ..] => !rest.iter().any(|b| (0x40..=0x7e).contains(b)),
        [b'O'] => true,
        [b']' | b'P', rest @ ..] => !rest.iter().any(|b| *b == 0x07 || *b == 0x1b),
        _ => false,
    }
}
