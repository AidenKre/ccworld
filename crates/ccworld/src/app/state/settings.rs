//! Keys on the open settings screen: a change applies at once and is saved.
//!
//! Must not know: how the screen is drawn, the settings file's format.

use ccworld_term::Key;

use super::App;
use crate::ui::settings::ScreenAction;

impl App {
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
}
