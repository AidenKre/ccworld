//! What a key does on the map, with no box open and no text being typed.
//!
//! Must not know: file formats, escape bytes.

use ccworld_term::{Key, Terminal};

use super::App;
use crate::ui::legend;
use crate::ui::rename::RenameState;
use crate::ui::select::Dir;
use crate::ui::settings::SettingsScreen;

/// What `n` says when there is nobody to go to.
pub(crate) const NOBODY_WAITS: &str = "no session needs you";

/// Said for `p` on the lighthouse while no keeper runs.
const NO_KEEPER: &str = "the keeper is not running · Enter starts it";

/// The direction a map key moves the selection: vim keys and arrows.
pub(crate) fn dir_of(key: Key) -> Option<Dir> {
    match key {
        Key::Char('h') | Key::Left => Some(Dir::Left),
        Key::Char('j') | Key::Down => Some(Dir::Down),
        Key::Char('k') | Key::Up => Some(Dir::Up),
        Key::Char('l') | Key::Right => Some(Dir::Right),
        _ => None,
    }
}

impl App {
    /// A key while no rename is open.
    pub(super) fn handle_key(&mut self, key: Key, term: &mut dyn Terminal, now_ms: u64) {
        if let Some(dir) = dir_of(key) {
            let ships = self.composer.positions();
            let (ghost, lamp) = (self.composer.unberthed(), self.composer.lighthouse());
            self.selection.step_dir(dir, ships, ghost, lamp);
            return;
        }
        let selected = self.selection.get().map(str::to_owned);
        match key {
            Key::Char('q') | Key::CtrlC => self.quit = true,
            Key::Tab | Key::BackTab => {
                let view = self.fleet.view(now_ms);
                self.selection.step_queue(key == Key::Tab, &view);
            }
            Key::Char('n') => self.highlight_waiting(now_ms),
            Key::Char('L') => self.selection.toggle_lighthouse(),
            Key::Enter => self.enter(term, now_ms),
            Key::Char('s') => self.settings = Some(SettingsScreen::open(&self.prefs)),
            Key::Char('u') => self.open_usage(now_ms),
            Key::Char('w') => self.open_watch(now_ms),
            Key::Char('p') => self.look_into(selected, term, now_ms),
            Key::Char('?') => {
                let porthole = term.reaches_screens();
                self.legend = Some(legend::Open { porthole });
            }
            Key::Char('r') => {
                if let Some(id) = selected
                    && let Some(name) = self.fleet.edit_name_of(&id)
                {
                    self.rename = Some(RenameState::new(&id, &name));
                }
            }
            _ => {}
        }
    }

    /// Opens the porthole on the selected session, or on the keeper from its lighthouse.
    fn look_into(&mut self, selected: Option<String>, term: &mut dyn Terminal, now_ms: u64) {
        if !self.selection.on_lighthouse() {
            self.open_porthole(selected, term, now_ms);
        } else if let Some(keeper) = self.fleet.view(now_ms).keeper {
            self.open_porthole(Some(keeper.id), term, now_ms);
        } else {
            self.raise(NO_KEEPER.to_owned(), now_ms);
        }
    }

    /// Switches to the selected session, or opens the keeper from its lighthouse.
    fn enter(&mut self, term: &mut dyn Terminal, now_ms: u64) {
        if self.selection.on_lighthouse() {
            self.open_keeper(now_ms);
        } else if let Some(id) = self.selection.get().map(str::to_owned)
            && let Some(pid) = self.fleet.pid_of(&id)
        {
            self.switch(id, pid, term);
        }
    }

    /// Selects the next one that needs the person; switching to it is left to Enter.
    fn highlight_waiting(&mut self, now_ms: u64) {
        let view = self.fleet.view(now_ms);
        if !self.selection.step_waiting(&view) {
            self.raise(NOBODY_WAITS.to_owned(), now_ms);
        }
    }
}
