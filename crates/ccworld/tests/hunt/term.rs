//! The terminal a random run drives: every write is played on a strict screen, replies to
//! switches and focus checks come on the next poll, and the size can change.
//!
//! Must not know: sessions, the app or the clock.

use std::collections::VecDeque;
use std::io;
use std::time::Duration;

use ccworld_term::diff::diff;
use ccworld_term::notify::notification_bytes;
use ccworld_term::testutil::Screen;
use ccworld_term::tty::{ENTER, LEAVE};
use ccworld_term::{Caps, Frame, Input, Notification, Terminal};

/// A terminal of `size` cells with a screen behind it.
pub(crate) struct HuntTerm {
    size: (u16, u16),
    pub(crate) screen: Screen,
    shown: Option<Frame>,
    replies: VecDeque<Input>,
    pub(crate) inputs: VecDeque<Input>,
    /// Every write since the screen was opened, oldest first.
    pub(crate) writes: Vec<Vec<u8>>,
}

impl HuntTerm {
    /// Opens a screen of `cols` x `rows` the way the real adapter does: `ENTER` first.
    pub(crate) fn new(cols: u16, rows: u16) -> HuntTerm {
        let mut t = HuntTerm {
            size: (cols, rows),
            screen: Screen::new(cols, rows),
            shown: None,
            replies: VecDeque::new(),
            inputs: VecDeque::new(),
            writes: Vec::new(),
        };
        t.write(ENTER);
        t
    }

    fn write(&mut self, bytes: &[u8]) {
        self.screen.play(bytes);
        self.writes.push(bytes.to_vec());
    }

    /// Gives the screen back the way the real adapter does: `LEAVE` last.
    pub(crate) fn close(&mut self) {
        self.write(LEAVE);
    }

    /// The window becomes `cols` x `rows` and the app is told by a resize report. A new size
    /// gives a new blank screen in the alternate screen and the writes counted afresh, and the
    /// answer is true; the same size changes nothing on the screen.
    pub(crate) fn resize(&mut self, cols: u16, rows: u16) -> bool {
        self.inputs.push_back(Input::Resize { cols, rows });
        if self.size == (cols, rows) {
            return false;
        }
        self.size = (cols, rows);
        self.screen = Screen::new(cols, rows);
        self.writes.clear();
        self.write(ENTER);
        true
    }
}

impl Terminal for HuntTerm {
    fn size(&self) -> (u16, u16) {
        self.size
    }

    fn caps(&self) -> Caps {
        Caps::default()
    }

    fn poll_input(&mut self, _timeout: Duration) -> Vec<Input> {
        self.replies
            .drain(..)
            .chain(self.inputs.drain(..))
            .collect()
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
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resize_gives_a_fresh_screen_and_tells_the_app() {
        let mut t = HuntTerm::new(30, 10);
        t.write(b"\x1b[1;1H");
        assert_eq!(t.writes.len(), 2);
        assert!(t.resize(50, 12));
        assert_eq!(t.size(), (50, 12));
        assert_eq!(t.writes, [ENTER.to_vec()]);
        assert!(t.screen.alt_screen());
        assert_eq!(
            t.poll_input(Duration::ZERO),
            [Input::Resize { cols: 50, rows: 12 }]
        );
    }

    #[test]
    fn a_resize_to_the_same_size_leaves_the_screen_alone() {
        let mut t = HuntTerm::new(30, 10);
        t.write(b"\x1b[1;1H");
        assert!(!t.resize(30, 10));
        assert_eq!(t.writes.len(), 2);
        assert_eq!(
            t.poll_input(Duration::ZERO),
            [Input::Resize { cols: 30, rows: 10 }]
        );
    }

    #[test]
    fn switches_and_focus_checks_are_answered_on_the_next_poll() {
        let mut t = HuntTerm::new(30, 10);
        t.focus_session(7);
        t.request_focused(&[7]);
        t.inputs.push_back(Input::FocusGained);
        assert_eq!(
            t.poll_input(Duration::ZERO),
            [
                Input::Switched {
                    pid: 7,
                    result: Ok(())
                },
                Input::Focused { pids: vec![] },
                Input::FocusGained
            ]
        );
        assert_eq!(t.poll_input(Duration::ZERO), []);
    }

    #[test]
    fn closing_leaves_the_alternate_screen() {
        let mut t = HuntTerm::new(30, 10);
        t.close();
        assert!(!t.screen.alt_screen());
        assert_eq!(t.writes.last().map(Vec::as_slice), Some(LEAVE));
    }
}
