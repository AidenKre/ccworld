//! What the adapter does differently in a terminal that is not kitty: it learns of a size
//! change from `SIGWINCH`, since few terminals send in-band reports (docs/decisions/0210). In
//! kitty, and until a host says otherwise, it does nothing.
//!
//! Must not know: the app's types.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use signal_hook::consts::SIGWINCH;

use super::Kitty;
use crate::Input;
use crate::host::Host;
use crate::tty::size;

/// What differs from kitty. The default is kitty: nothing differs.
#[derive(Debug, Default)]
pub(super) struct Plain {
    /// Set by `SIGWINCH`; `None` in kitty, whose reports say the new size themselves.
    pub(super) resized: Option<Arc<AtomicBool>>,
}

impl Kitty {
    /// This terminal behaving as `host` needs. Fails when the handler for `SIGWINCH` cannot be
    /// installed, which only a host that is not kitty asks for.
    pub fn with_host(mut self, host: Host) -> io::Result<Kitty> {
        if !host.kitty {
            let resized = Arc::default();
            signal_hook::flag::register(SIGWINCH, Arc::clone(&resized))?;
            self.plain.resized = Some(resized);
        }
        Ok(self)
    }

    /// Takes a size change that only a signal has told of. A report that already gave the new
    /// size leaves nothing to do.
    pub(super) fn follow_signalled_size(&mut self) {
        let signalled = self.plain.resized.as_ref();
        if !signalled.is_some_and(|flag| flag.swap(false, Ordering::SeqCst)) {
            return;
        }
        if let Some((cols, rows)) = size(self.runner.as_ref()).filter(|&s| s != self.size) {
            self.keep(vec![Input::Resize { cols, rows }], None);
        }
    }
}
