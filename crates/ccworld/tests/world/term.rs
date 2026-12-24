//! The terminal the scenario stories drive: a fake that plays every write onto a strict screen.
//! It must not know about sessions, the app or the clock.

use std::collections::VecDeque;
use std::io;
use std::time::Duration;

use ccworld_term::diff::diff;
use ccworld_term::notify::notification_bytes;
use ccworld_term::testutil::Screen;
use ccworld_term::tty::{ENTER, LEAVE};
use ccworld_term::{Caps, Frame, Input, Notification, Sprite, Terminal};

/// The terminal as ccworld drives it, with a screen behind it: frames are diffed against the
/// last one and played, notices are played as their OSC 99 bytes, and switches and focus
/// checks are answered (switched, and focused as the story says) by the next poll.
pub(crate) struct Term {
    pub(crate) screen: Screen,
    /// The pictures wanted over the screen, as the last frame left them.
    pub(crate) sprites: Vec<Sprite>,
    /// Whether the terminal lays pictures over its cells, as kitty does. Off, the ships are
    /// in the cells, where the stories look for them; a story about the pictures turns it on.
    pub(crate) pictures: bool,
    /// The window size the app is told, and whether the terminal can scale text.
    window: (u16, u16),
    caps: Caps,
    /// Pids whose windows have focus, as a focus check answers.
    pub(crate) focused: Vec<u32>,
    shown: Option<Frame>,
    replies: VecDeque<Input>,
    pub(crate) keys: VecDeque<Input>,
    /// Every write, oldest first.
    pub(crate) writes: Vec<Vec<u8>>,
    /// What a termination signal would set; `None` until a story sets it.
    pub(crate) signalled: Option<i32>,
    /// What a window switch answers with when it fails; `None` answers that it worked.
    pub(crate) switch_error: Option<String>,
    /// The pid of every window switch asked for, oldest first.
    pub(crate) switches: Vec<u32>,
}

impl Term {
    /// Opens the screen the way the real adapter does: `ENTER` first.
    pub(crate) fn new(cols: u16, rows: u16, text_scale: bool) -> Term {
        let mut t = Term {
            screen: Screen::new(cols, rows),
            sprites: Vec::new(),
            pictures: false,
            window: (cols, rows),
            caps: Caps { text_scale },
            focused: Vec::new(),
            shown: None,
            replies: VecDeque::new(),
            keys: VecDeque::new(),
            writes: Vec::new(),
            signalled: None,
            switch_error: None,
            switches: Vec::new(),
        };
        t.write(ENTER);
        t
    }

    /// The window becomes `cols` x `rows` and the terminal reports it, as mode 2048 does. The
    /// screen starts again blank at the new size, as a resized terminal's does, and the next
    /// frame is painted whole.
    pub(crate) fn resize(&mut self, cols: u16, rows: u16) {
        self.window = (cols, rows);
        self.screen = Screen::new(cols, rows);
        self.write(ENTER);
        self.keys.push_back(Input::Resize { cols, rows });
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
        self.window
    }

    fn caps(&self) -> Caps {
        self.caps
    }

    fn cell_pixels(&self) -> Option<(u16, u16)> {
        self.pictures.then_some((8, 16))
    }

    fn set_sprites(&mut self, sprites: Vec<Sprite>) {
        self.sprites = sprites;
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
        self.switches.push(pid);
        let result = self.switch_error.clone().map_or(Ok(()), Err);
        self.replies.push_back(Input::Switched { pid, result });
    }

    fn request_focused(&mut self, pids: &[u32]) {
        let pids = pids
            .iter()
            .copied()
            .filter(|p| self.focused.contains(p))
            .collect();
        self.replies.push_back(Input::Focused { pids });
    }

    fn remote_status(&self) -> Option<String> {
        None
    }

    fn signalled(&self) -> Option<i32> {
        self.signalled
    }
}
