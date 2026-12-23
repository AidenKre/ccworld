//! The app's part in the logbook: each tick's view goes to it, and a run that ends closes it.
//!
//! Must not know: the file's format.

use super::App;
use crate::logbook::Logbook;
use crate::model::types::FleetView;

impl App {
    /// This app logging its sessions' changes of state in `logbook`.
    #[must_use]
    pub fn with_logbook(mut self, logbook: Logbook) -> App {
        self.logbook = Some(logbook);
        self
    }

    /// Logs what `view` shows that is new.
    pub(crate) fn note_logbook(&mut self, view: &FleetView, probe_failed: bool, now_ms: u64) {
        if let Some(logbook) = &mut self.logbook {
            logbook.note(view, probe_failed, now_ms);
        }
    }

    /// Logs that ccworld closed at `now_ms`; nothing more is logged after it.
    pub fn finish_logbook(&mut self, now_ms: u64) {
        if let Some(logbook) = self.logbook.take() {
            logbook.close(now_ms);
        }
    }
}
