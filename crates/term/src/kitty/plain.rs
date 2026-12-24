//! What the adapter does differently in a terminal that is not kitty: it learns of a size
//! change from `SIGWINCH`, since few terminals send in-band reports (docs/decisions/0210), and
//! sends quadrants where octants are not expected (0211), and says what it cannot do once, at
//! the start (0212). In kitty, and until a host says otherwise, it does nothing.
//!
//! Must not know: the app's types.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use signal_hook::consts::SIGWINCH;

use super::Kitty;
use crate::Input;
use crate::host::{Host, NO_SWITCHING};
use crate::tty::size;

/// How long the status says that this terminal cannot switch windows: long enough to be read,
/// and then the top bar has its room back.
const SAY_FOR: Duration = Duration::from_secs(30);

/// What differs from kitty. The default is kitty: nothing differs.
#[derive(Debug, Default)]
pub(super) struct Plain {
    /// Set by `SIGWINCH`; `None` in kitty, whose reports say the new size themselves.
    pub(super) resized: Option<Arc<AtomicBool>>,
    /// Octants are replaced by quadrants in what is written.
    quadrants: bool,
    /// Until when the status says that windows cannot be switched; `None` in kitty.
    said_until: Option<Instant>,
}

impl Plain {
    /// `status`, without the words that this terminal cannot switch windows once they have
    /// been shown for `SAY_FOR`.
    pub(super) fn say_once(&self, status: Option<String>, now: Instant) -> Option<String> {
        let said = self.said_until.is_some_and(|until| now >= until);
        status.filter(|words| !(said && words == NO_SWITCHING))
    }

    /// Makes `frame`, the bytes of a frame, fit the host's characters.
    pub(super) fn fit(&self, frame: &mut Vec<u8>) {
        if self.quadrants {
            crate::cells::rewrite(frame);
        }
    }
}

impl Kitty {
    /// This terminal behaving as `host` needs. Fails when the handler for `SIGWINCH` cannot be
    /// installed, which only a host that is not kitty asks for.
    pub fn with_host(mut self, host: Host) -> io::Result<Kitty> {
        self.plain.quadrants = !host.octants;
        if !host.kitty {
            let resized = Arc::default();
            signal_hook::flag::register(SIGWINCH, Arc::clone(&resized))?;
            self.plain.resized = Some(resized);
            self.plain.said_until = Instant::now().checked_add(SAY_FOR);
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

#[cfg(test)]
mod tests {
    use super::{NO_SWITCHING, Plain, SAY_FOR};
    use std::time::Instant;

    #[test]
    fn the_words_about_switching_are_shown_for_a_while_and_no_other_words_are_taken() {
        let now = Instant::now();
        let plain = Plain {
            said_until: now.checked_add(SAY_FOR),
            ..Plain::default()
        };
        let words = || Some(NO_SWITCHING.to_string());
        let other = || Some("the remote control thread stopped".to_string());
        assert_eq!(plain.say_once(words(), now), words());
        assert_eq!(plain.say_once(words(), now + SAY_FOR), None);
        assert_eq!(plain.say_once(other(), now + SAY_FOR), other());
        assert_eq!(Plain::default().say_once(words(), now + SAY_FOR), words());
    }
}
