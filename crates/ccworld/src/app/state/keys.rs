//! What a key does while no text is being typed: on the map and on the settings screen.
//!
//! Must not know: file formats, escape bytes.

use ccworld_term::{Key, Terminal};

use super::App;
use crate::ui::legend;
use crate::ui::rename::RenameState;
use crate::ui::select::Dir;
use crate::ui::settings::{ScreenAction, SettingsScreen};

/// The direction a map key moves the selection: vim keys and arrows.
pub(super) fn dir_of(key: Key) -> Option<Dir> {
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
            Key::Char('?') => self.legend = Some(legend::Open),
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

    /// A key while the settings screen is open. A change is applied at once and saved. A save
    /// that fails is reported; sea ice, notifications and the clock stay as chosen until the file
    /// is next read, and the keeper's fields show what the file says.
    pub(super) fn handle_settings(&mut self, key: Key, now_ms: u64) {
        let Some(screen) = self.settings.as_mut() else {
            return;
        };
        match screen.key(key) {
            ScreenAction::None => {}
            ScreenAction::Close => self.settings = None,
            ScreenAction::Changed(p) => {
                let seen = self.prefs_file.prefs();
                // Saving reads the file first, so afterwards, saved or not, the screen is
                // rebuilt on what the file holds: a value left over from before would be
                // written back by the next save as if the user had chosen it.
                let saved = self.prefs_file.set(&p, self.uid);
                let (read, was) = (self.prefs_file.prefs(), self.prefs.snow);
                self.prefs = match &saved {
                    Ok(()) => read,
                    Err(_) => read.with_unsaved(&seen, &p),
                };
                screen.set_prefs(&self.prefs);
                if self.prefs.snow != was {
                    self.composer.set_snow(self.prefs.snow);
                }
                if let Err(e) = saved {
                    self.raise(format!("could not save settings: {e}"), now_ms);
                }
            }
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
            self.raise("no session needs you".to_owned(), now_ms);
        }
    }
}
