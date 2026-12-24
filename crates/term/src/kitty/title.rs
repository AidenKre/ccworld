//! The window's title, which kitty shows on the tab: written only when it changes, and the one
//! there before is kept on the terminal's title stack and put back on the way out.
//!
//! Must not know: what a title says.

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::notify::clean;
use crate::tty::outbox::Outbox;
use crate::tty::write_all_blocking;

/// Pushes the window's title onto the terminal's stack (XTWINOPS 22, `2` the title alone).
const SAVE: &str = "\x1b[22;2t";
/// Pops it back.
const RESTORE: &[u8] = b"\x1b[23;2t";
/// The most bytes of a title that are written.
const MAX_BYTES: usize = 200;

/// The title as the terminal was last told it.
#[derive(Default)]
pub(super) struct Title {
    /// What was written last; none before the first.
    written: Option<String>,
    /// Set once the title from before was pushed.
    saved: Arc<AtomicBool>,
}

impl Title {
    /// The flag saying there is a title to put back.
    pub(super) fn saved(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.saved)
    }

    /// Writes `title` if it differs from the one written last, saving the one before ccworld
    /// ahead of the first. Control characters are never written raw. While the terminal is not
    /// reading, or a write fails, nothing is remembered and the next call tries again.
    pub(super) fn set(&mut self, out: &mut Outbox, title: &str) {
        if self.written.as_deref() == Some(title) {
            return;
        }
        let save = if self.saved.load(Ordering::SeqCst) {
            ""
        } else {
            SAVE
        };
        let mut bytes = format!("{save}\x1b]2;{}\x07", clean(title, MAX_BYTES)).into_bytes();
        if out.post(&mut bytes).is_ok() {
            self.written = Some(title.to_owned());
            self.saved.store(true, Ordering::SeqCst);
        }
    }
}

/// Puts the saved title back, when `saved` says one was. A failure is passed over: nothing can
/// be done about it.
pub(super) fn restore(out: &mut dyn Write, saved: &AtomicBool) {
    if saved.load(Ordering::SeqCst) {
        match write_all_blocking(out, RESTORE) {
            Ok(()) | Err(_) => {}
        }
    }
}

/// [`restore`], unless `done` says the terminal has been put back already.
pub(super) fn restore_once(out: &mut dyn Write, done: &AtomicBool, saved: &AtomicBool) {
    if !done.load(Ordering::SeqCst) {
        restore(out, saved);
    }
}
