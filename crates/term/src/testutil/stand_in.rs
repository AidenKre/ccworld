//! `StandIn`: the real terminal adapter writing to a `Screen`, so that a test sees what a
//! person would see after each frame the adapter is given, and can make a write fail.
//!
//! Must not know: the app's types, or how a frame was made.

use std::io::{self, Write};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::Screen;
use crate::kitty::{Incoming, Kitty, Parts};
use crate::tty::Runner;
use crate::{Caps, Frame, Rgb, Style, Terminal};

/// What the adapter wrote and has not been played yet, and how the next write is to go.
#[derive(Default)]
struct Line {
    bytes: Vec<u8>,
    /// Set to fail a write; true once the part that still arrives has been taken.
    failing: Option<bool>,
}

/// The adapter's output.
#[derive(Clone, Default)]
struct Wire(Arc<Mutex<Line>>);

impl Wire {
    fn line(&self) -> MutexGuard<'_, Line> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Write for Wire {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut line = self.line();
        let take = match line.failing {
            None => buf.len(),
            Some(false) => {
                line.failing = Some(true);
                (buf.len() / 2).max(1)
            }
            Some(true) => {
                line.failing = None;
                return Err(io::ErrorKind::BrokenPipe.into());
            }
        };
        line.bytes.extend(buf.iter().take(take));
        Ok(take)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// An `stty` that says yes to everything.
struct Stty;

impl Runner for Stty {
    fn run(&self, _args: &[&str]) -> io::Result<String> {
        Ok(String::new())
    }
}

/// A screen of `size` cells that shows nothing ccworld draws, for one whose content is not
/// known: a cell that the next frame leaves unwritten is then seen.
fn unknown(size: (u16, u16)) -> Screen {
    let style = Style {
        fg: Rgb::new(255, 0, 255),
        bg: Rgb::new(0, 255, 0),
        bold: true,
    };
    let cells = usize::from(size.0) * usize::from(size.1);
    let junk = (0..cells).map(|at| Some(('?', style, at))).collect();
    Screen::from_cells(usize::from(size.0), junk)
}

/// The real adapter on a screen. A screen of a new size, and one after a failed write, holds
/// junk until the adapter paints over it.
pub struct StandIn {
    term: Kitty,
    wire: Wire,
    screen: Screen,
    size: (u16, u16),
}

impl StandIn {
    /// Starts the adapter on a terminal that answers that it scales text.
    pub fn new() -> io::Result<StandIn> {
        let wire = Wire::default();
        let (replies, incoming) = mpsc::channel();
        // The cursor reports of a terminal that scales text, waiting for the probe.
        let report = b"\x1b[5;1R\x1b[5;3R\x1b[5;5R".to_vec();
        replies
            .send(Incoming::Bytes(report, Instant::now()))
            .map_err(io::Error::other)?;
        let mut term = Kitty::start(Parts {
            out: Box::new(wire.clone()),
            incoming,
            runner: Box::new(Stty),
            probe_timeout: Duration::from_secs(5),
            signalled: Arc::default(),
        })?;
        // What it has written is played as soon as `present` returns.
        term.wait_for_writes();
        // What entering the screen and probing wrote is not part of any frame.
        wire.line().bytes.clear();
        Ok(StandIn {
            term,
            wire,
            screen: unknown((0, 0)),
            size: (0, 0),
        })
    }

    /// What the adapter found the terminal supports.
    pub fn caps(&self) -> Caps {
        self.term.caps()
    }

    /// Has the next frame that writes anything fail after a part of it has arrived.
    pub fn fail_next_write(&mut self) {
        self.wire.line().failing = Some(false);
    }

    /// Presents `frame`, through `present_touched` when `touched` names the cells that changed,
    /// and plays what arrived.
    ///
    /// # Panics
    ///
    /// If a whole write holds bytes the `Screen` rejects.
    pub fn show(&mut self, frame: &Frame, touched: Option<&[(u16, u16)]>) -> io::Result<()> {
        let size = (frame.cols(), frame.rows());
        if size != self.size {
            (self.size, self.screen) = (size, unknown(size));
        }
        let shown = match touched {
            Some(cells) => self.term.present_touched(frame, cells),
            None => self.term.present(frame),
        };
        let bytes = std::mem::take(&mut self.wire.line().bytes);
        match shown {
            Ok(()) => self.screen.play(&bytes),
            Err(_) => self.screen = unknown(size),
        }
        shown
    }

    /// The screen as the frames so far have left it.
    pub fn screen(&self) -> &Screen {
        &self.screen
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cell;

    fn frame(chars: &str) -> Frame {
        let style = Style {
            fg: Rgb::new(1, 2, 3),
            bg: Rgb::new(4, 5, 6),
            bold: false,
        };
        let blank = Cell::Glyph { ch: ' ', style };
        let mut frame = Frame::new(8, 2, blank);
        for (col, ch) in (0..).zip(chars.chars()) {
            frame.set(col, 0, Cell::Glyph { ch, style });
        }
        frame
    }

    #[test]
    fn it_shows_whole_frames_and_named_cells_of_a_terminal_that_scales_text() {
        let mut term = StandIn::new().unwrap();
        assert!(term.caps().text_scale);
        term.show(&frame("abc"), None).unwrap();
        assert_eq!(term.screen().row_text(0), "abc");
        term.show(&frame("axc"), Some(&[(1, 0)])).unwrap();
        assert_eq!(term.screen().row_text(0), "axc");
        // Only the cells named are written, so one left out stays as it was.
        term.show(&frame("yxz"), Some(&[(2, 0)])).unwrap();
        assert_eq!(term.screen().row_text(0), "axz");
    }

    #[test]
    fn a_failed_write_leaves_junk_that_the_next_frame_paints_over() {
        let mut term = StandIn::new().unwrap();
        term.show(&frame("abc"), None).unwrap();
        term.fail_next_write();
        let err = term.show(&frame("abd"), None).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);
        assert_eq!(term.screen().row_text(0), "????????");
        term.show(&frame("abd"), Some(&[])).unwrap();
        assert_eq!(term.screen().row_text(0), "abd");
        assert_eq!(term.screen().row_text(1), "");
    }

    #[test]
    fn a_failing_write_takes_half_and_then_refuses_once() {
        let mut wire = Wire::default();
        wire.line().failing = Some(false);
        assert_eq!(wire.write(b"abcd").unwrap(), 2);
        assert!(wire.write(b"cd").is_err());
        assert_eq!(wire.write(b"ef").unwrap(), 2);
        assert_eq!(wire.line().bytes, b"abef");
    }

    #[test]
    fn a_window_of_a_new_size_is_painted_whole() {
        let mut term = StandIn::new().unwrap();
        term.show(&frame("abc"), None).unwrap();
        let mut wide = Frame::new(9, 3, frame("").get(0, 0).unwrap());
        wide.set(8, 2, frame("q").get(0, 0).unwrap());
        term.show(&wide, None).unwrap();
        assert_eq!(term.screen().cells().len(), 27);
        assert_eq!(term.screen().row_text(2), "        q");
        assert_eq!(term.screen().row_text(0), "");
    }
}
