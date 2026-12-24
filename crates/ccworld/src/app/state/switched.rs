//! What the answer to a window switch does: the session counts as visited, or the flash says why
//! not, and in a terminal that cannot switch, where the session is (docs/decisions/0212).
//!
//! Must not know: how a switch is made.

use ccworld_term::host;

use super::App;
use crate::ui::settings::shown_path;

impl App {
    /// Takes the answer for `pid` that `Input::Switched` carried.
    pub(super) fn switched(&mut self, pid: u32, result: &Result<(), String>, now_ms: u64) {
        let id = self.pending_switch.remove(&pid);
        let why = match (result, id.as_deref()) {
            (Ok(()), Some(id)) => return self.fleet.visit(id, now_ms),
            (Ok(()), None) => return,
            (Err(why), _) => why,
        };
        let folder = id.and_then(|id| self.fleet.folder_of(&id));
        let words = match (host::place(why), folder) {
            (Some(place), Some(folder)) => {
                let folder = shown_path(&folder.to_string_lossy(), &self.home);
                format!("that session is in {folder} {place}")
            }
            (Some(place), None) => format!("that session is {place}"),
            (None, _) => format!("could not switch: {why}"),
        };
        self.raise(words, now_ms);
    }
}
