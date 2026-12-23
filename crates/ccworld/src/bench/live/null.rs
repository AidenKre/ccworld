//! The terminal of the live bench: it counts the bytes a real one would be sent.
//!
//! Must not know: what the run is made of or how its figures are judged.

use std::io;
use std::time::{Duration, Instant};

use ccworld_term::diff::diff;
use ccworld_term::graphics::Layer;
use ccworld_term::{Caps, Frame, Input, Notification, Sprite, Terminal};

use super::chores::Chores;
use super::pace::{self, Wait};

/// The cell reported, in device pixels: 680 x 200 cells in a window of 2720 x 1600.
const CELL: (u16, u16) = (4, 8);

/// A terminal that diffs every frame into a counter and shows nothing. It reports a fine size
/// and text scaling, and answers every focus check with "no window is focused".
pub struct NullTerminal {
    /// Columns and rows reported.
    pub(super) size: (u16, u16),
    /// Bytes the diffs would have written.
    pub(super) bytes: u64,
    /// Notifications sent.
    pub(super) notices: u64,
    /// Frames presented.
    pub(super) frames: u64,
    /// The frame shown last, which the next diff starts from.
    pub(super) prev: Option<Frame>,
    /// The pictures over it.
    pub(super) pictures: Layer,
    /// Bytes written per frame.
    pub(super) per_frame: Vec<u64>,
    /// When each frame was presented.
    pub(super) at: Vec<Instant>,
    /// When the terminal was made.
    pub(super) born: Instant,
    /// Milliseconds from `born` to the first frame.
    pub(super) first_ms: Option<u64>,
    /// True while a focus check waits for its answer.
    pub(super) asked: bool,
    /// What the bench does while the app waits.
    pub(super) chores: Option<Chores>,
    /// How the rest of a wait passes.
    pub(super) wait: Wait,
}

impl NullTerminal {
    /// A terminal of `cols` by `rows` cells that has shown nothing yet.
    pub fn new(cols: u16, rows: u16) -> NullTerminal {
        NullTerminal {
            size: (cols, rows),
            bytes: 0,
            notices: 0,
            frames: 0,
            prev: None,
            pictures: Layer::default(),
            per_frame: Vec::new(),
            at: Vec::new(),
            born: Instant::now(),
            first_ms: None,
            asked: false,
            chores: None,
            wait: Box::new(pace::sleep_rest),
        }
    }

    /// Total bytes the frames presented so far would have written.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// How many notifications were sent.
    pub fn notices(&self) -> u64 {
        self.notices
    }

    /// How many frames were presented.
    pub fn frames(&self) -> u64 {
        self.frames
    }
}

impl Terminal for NullTerminal {
    fn size(&self) -> (u16, u16) {
        self.size
    }

    fn caps(&self) -> Caps {
        Caps { text_scale: true }
    }

    /// Answers a pending focus check at once; otherwise sleeps the whole `timeout`, as a
    /// terminal with nothing to say would.
    fn poll_input(&mut self, timeout: Duration) -> Vec<Input> {
        if std::mem::take(&mut self.asked) {
            return vec![Input::Focused { pids: Vec::new() }];
        }
        let from = Instant::now();
        if let Some(chores) = self.chores.as_mut().filter(|_| !timeout.is_zero()) {
            chores.work(from);
        }
        (self.wait)(timeout, from.elapsed());
        Vec::new()
    }

    fn present(&mut self, frame: &Frame) -> io::Result<()> {
        let mut out = Vec::new();
        diff(self.prev.as_ref(), frame, self.caps(), &mut out);
        let size = (frame.cols(), frame.rows());
        if self
            .prev
            .as_ref()
            .is_none_or(|p| (p.cols(), p.rows()) != size)
        {
            self.pictures.forget();
        }
        self.pictures.write(CELL, &mut out);
        let written = out.len() as u64;
        self.bytes += written;
        self.frames += 1;
        self.per_frame.push(written);
        self.at.push(Instant::now());
        if self.first_ms.is_none() {
            self.first_ms = Some(u64::try_from(self.born.elapsed().as_millis()).unwrap_or(0));
        }
        // Into the grid already held, as the terminal does: a new one for each frame is churn.
        let held = self.prev.get_or_insert_with(|| frame.clone());
        held.clone_from(frame);
        Ok(())
    }

    fn cell_pixels(&self) -> Option<(u16, u16)> {
        Some(CELL)
    }

    fn set_sprites(&mut self, sprites: Vec<Sprite>) {
        self.pictures.set(sprites);
    }

    fn notify(&mut self, _n: &Notification) -> io::Result<()> {
        self.notices += 1;
        Ok(())
    }

    fn focus_session(&mut self, _pid: u32) {}

    fn request_focused(&mut self, _pids: &[u32]) {
        self.asked = true;
    }

    fn remote_status(&self) -> Option<String> {
        None
    }

    fn signalled(&self) -> Option<i32> {
        None
    }
}
