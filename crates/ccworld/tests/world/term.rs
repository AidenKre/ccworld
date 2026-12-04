//! The terminal the scenario stories drive: a fake that plays every write onto a strict screen.
//! It must not know about sessions, the app or the clock.

use std::collections::VecDeque;
use std::io;
use std::time::Duration;

use ccworld_term::diff::diff;
use ccworld_term::notify::notification_bytes;
use ccworld_term::testutil::Screen;
use ccworld_term::tty::{ENTER, LEAVE};
use ccworld_term::{Caps, Frame, Input, Notification, Terminal};

use super::{COLS, ROWS};

/// The terminal as ccworld drives it, with a screen behind it: frames are diffed against the
/// last one and played, notices are played as their OSC 99 bytes, and switches and focus
/// checks are answered (switched, nothing focused) by the next poll.
pub(crate) struct Term {
    pub(crate) screen: Screen,
    shown: Option<Frame>,
    replies: VecDeque<Input>,
    pub(crate) keys: VecDeque<Input>,
    /// Every write, oldest first.
    pub(crate) writes: Vec<Vec<u8>>,
    /// What a termination signal would set; `None` until a story sets it.
    pub(crate) signalled: Option<i32>,
}

impl Term {
    /// Opens the screen the way the real adapter does: `ENTER` first.
    pub(crate) fn new() -> Term {
        let mut t = Term {
            screen: Screen::new(COLS, ROWS),
            shown: None,
            replies: VecDeque::new(),
            keys: VecDeque::new(),
            writes: Vec::new(),
            signalled: None,
        };
        t.write(ENTER);
        t
    }

    pub(crate) fn write(&mut self, bytes: &[u8]) {
        self.screen.play(bytes);
        self.writes.push(bytes.to_vec());
    }

    /// Gives the screen back the way the real adapter does: `LEAVE` last.
    pub(crate) fn close(&mut self) {
        self.write(LEAVE);
    }
}

impl Terminal for Term {
    fn size(&self) -> (u16, u16) {
        (COLS, ROWS)
    }

    fn caps(&self) -> Caps {
        Caps::default()
    }

    fn poll_input(&mut self, _timeout: Duration) -> Vec<Input> {
        self.replies.drain(..).chain(self.keys.drain(..)).collect()
    }

    fn present(&mut self, frame: &Frame) -> io::Result<()> {
        let mut out = Vec::new();
        diff(self.shown.as_ref(), frame, self.caps(), &mut out);
        if !out.is_empty() {
            self.write(&out);
        }
        self.shown = Some(frame.clone());
        Ok(())
    }

    fn notify(&mut self, n: &Notification) -> io::Result<()> {
        let bytes = notification_bytes(n)?;
        self.write(&bytes);
        Ok(())
    }

    fn focus_session(&mut self, pid: u32) {
        let result = Ok(());
        self.replies.push_back(Input::Switched { pid, result });
    }

    fn request_focused(&mut self, _pids: &[u32]) {
        self.replies.push_back(Input::Focused { pids: Vec::new() });
    }

    fn remote_status(&self) -> Option<String> {
        None
    }

    fn signalled(&self) -> Option<i32> {
        self.signalled
    }
}
