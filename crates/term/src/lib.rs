//! Everything terminal-specific: escape sequences, kitty protocols, raw mode, the
//! remote-control socket, a process's `KITTY_*` environment and the words of terminal notices.
//! The app sees only `Terminal`, `Frame`, `Cell`, `Rgb`, `Input`, `Key` with `Mods` and `Base`, `Caps`,
//! `Notification`, `OpenArgs`, `ScreenText` with `Typed` for another session's window, `open()`, `find_program()`, `hide_from_children()` with
//! `without_hidden()` for the processes it starts, `Sprite` and `Picture` for images over the cells,
//! and for a tab of its own
//! `open_or_focus()` and `focus_marked()` with `TabRequest`, `TabProgram`, `Outcome` and `Reason`.
//!
//! Must not know: the app's types.

pub mod cells;
pub mod diff;
pub mod frame;
pub mod graphics;
pub mod host;
pub mod input;
mod key;
pub mod kitty;
pub mod locate;
pub mod ls;
pub mod notify;
pub mod pane;
pub mod porthole;
pub mod rc;
mod switching;
pub mod tab;
#[cfg(any(test, feature = "testutil"))]
pub mod testutil;
pub mod textsize;
pub mod tty;
pub mod worker;

pub use frame::{Cell, Frame, GlyphCode, MAX_SCALE, Rgb, Style, glyph_code};
pub use graphics::{Picture, Sprite};
pub use host::without_remote;
pub use key::{Base, Key, Mods};
pub use kitty::end_by_signal;
pub use pane::{PaneCell, PaneColor, PaneImage, PaneStyle, ScreenText};
pub use porthole::{Scroll, Typed};
pub use switching::switching_step;
pub use tab::{Outcome, Reason, TabProgram, TabRequest, focus_marked, open_or_focus};
pub use tty::{find_program, hide_from_children, without_hidden};

use std::collections::BTreeMap;
use std::io;
use std::time::Duration;

/// What the terminal turned out to support.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Caps {
    /// Whether characters can be enlarged across several cells, so `Cell::Scaled` is drawn
    /// big rather than as its plain character.
    pub text_scale: bool,
}

/// What the mouse did, and where. Given only while the terminal is typing into another window
/// ([`Terminal::set_typing`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mouse {
    /// The cell under the pointer as (column, row), counted from 0.
    pub at: (u16, u16),
    /// What happened there.
    pub action: MouseAction,
}

/// One thing a mouse does. A button's code is its number (0 left, 1 middle, 2 right) with 4
/// added for Shift, 8 for Alt and 16 for Control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseAction {
    /// A button went down.
    Press(u8),
    /// A button came up.
    Release(u8),
    /// The wheel was turned away from the person, towards what is above.
    WheelUp,
    /// The wheel was turned towards the person.
    WheelDown,
}

/// Something that happened at the terminal, or the answer to a queued remote call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    /// A key was pressed.
    Key(Key),
    /// Text was pasted. Control characters (newlines, tabs, escapes) are already left out and
    /// no more than `input::PASTE_KEEP` characters are kept: the rest of a longer paste was
    /// read and thrown away. Never empty, and never given for a paste whose end did not
    /// arrive.
    Paste(String),
    /// A paste that began while typing into another window: `Typed::Paste` of the whole of
    /// it, or `None` when it was too long or its end never came, and then none of it is given.
    WholePaste(Option<Typed>),
    /// The mouse was used while typing into another window.
    Mouse(Mouse),
    /// The answer to `Terminal::request_screen`, also given after keys were sent.
    Screen {
        /// The session's pid.
        pid: u32,
        /// What its window shows, or plain words saying why that cannot be shown.
        result: Result<ScreenText, &'static str>,
    },
    /// Something given to `Terminal::send_typed` was not sent.
    SendFailed {
        /// The session's pid.
        pid: u32,
        /// Plain words saying why.
        why: &'static str,
    },
    /// The window now has this many cells.
    Resize {
        /// Width in cells.
        cols: u16,
        /// Height in cells.
        rows: u16,
    },
    /// The terminal window gained focus.
    FocusGained,
    /// The terminal window lost focus.
    FocusLost,
    /// The answer to `Terminal::request_visibility`.
    Visibility {
        /// True only when the app's window is known to be behind another tab of its OS window;
        /// false when it is showing and whenever that cannot be told.
        hidden: bool,
    },
    /// The person clicked the notification sent with this id.
    NotificationClicked {
        /// The id given in `Notification::id`.
        id: String,
    },
    /// Where the cursor is, counted from 1 at the top left as the terminal reports it, unlike
    /// `Frame`, which counts from 0.
    CursorReport {
        /// The row, from 1.
        row: u16,
        /// The column, from 1.
        col: u16,
    },
    /// The answer to `Terminal::request_focused`.
    Focused {
        /// Those of the asked pids whose window has focus now.
        pids: Vec<u32>,
    },
    /// The answer to `Terminal::focus_session`.
    Switched {
        /// The pid that was asked for.
        pid: u32,
        /// `Ok` once its window has focus, else plain words saying why not.
        result: Result<(), String>,
    },
}

/// A desktop notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    /// Comes back in `Input::NotificationClicked` when the person clicks it. One or more of
    /// `A-Z`, `a-z`, `0-9`, `_` and `-`; see `Terminal::notify`.
    pub id: String,
    /// The first line.
    pub title: String,
    /// The text under the title.
    pub body: String,
}

/// Told how long one write to the terminal took, on the thread that made it, so it must be
/// quick and never block.
pub type WriteTimer = Box<dyn Fn(std::time::Duration) + Send + Sync>;

/// What one `Terminal::present` wrote.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PresentStats {
    /// Bytes handed over to be written to the terminal; 0 when the frame matched the one on screen.
    pub bytes: u64,
    /// Cells the diff drew again.
    pub cells: u64,
}

/// The terminal as the app sees it. One adapter implements it for the real terminal; tests
/// implement it with a fake.
pub trait Terminal {
    /// The current size as (cols, rows).
    fn size(&self) -> (u16, u16);

    /// What the terminal supports. Fixed for the life of the value.
    fn caps(&self) -> Caps;

    /// Waits at most `timeout` for input and returns what arrived, oldest first. Returns as
    /// soon as anything arrives; an empty list means the time ran out.
    fn poll_input(&mut self, timeout: Duration) -> Vec<Input>;

    /// Shows `frame`, writing only what differs from the frame shown last. The call does not
    /// wait for the terminal to read what it writes, but for a moment where the whole screen
    /// is drawn: a failure to write is told by a later
    /// call, at the latest the next one. While an earlier write is under way the frame is left
    /// out, and a later call brings the screen up to date.
    fn present(&mut self, frame: &Frame) -> io::Result<()>;

    /// [`Terminal::present`] for a `frame` that differs from the one shown last in `cells`
    /// alone, `(col, row)` in row-major order without repeats, none of them an enlarged or
    /// covered char: an adapter may then leave the rest of the frame unlooked at. The default
    /// looks at all of it.
    fn present_touched(&mut self, frame: &Frame, _cells: &[(u16, u16)]) -> io::Result<()> {
        self.present(frame)
    }

    /// The size of one cell in device pixels, as (width, height): `None` while it is unknown
    /// or the terminal has not said that it shows images. The default says `None`.
    fn cell_pixels(&self) -> Option<(u16, u16)> {
        None
    }

    /// Shows exactly `sprites` over the cells from the next `present` or `present_touched`
    /// on, writing only what moved, changed or went. While `cell_pixels` is `None` nothing is
    /// written. The default shows none.
    fn set_sprites(&mut self, _sprites: Vec<Sprite>) {}

    /// What the last `present` wrote. A terminal that does not count says nothing was written.
    fn last_present(&self) -> PresentStats {
        PresentStats::default()
    }

    /// Tells `timer` how long each write to the terminal from now on takes. The default
    /// writes nothing of its own to time.
    fn time_writes(&mut self, _timer: WriteTimer) {}

    /// Has the window's title, which the terminal shows on its tab, read `title`: written
    /// only when it differs from the last one written, and not while the terminal is not
    /// reading, when a later call tries again. The title from before the first is put back
    /// when the terminal is. Control characters are never written raw. The default has no
    /// title to set.
    fn set_title(&mut self, _title: &str) {}

    /// Sends a desktop notification. An id that is empty or holds a character outside
    /// `[A-Za-z0-9_-]` is rejected with `io::ErrorKind::InvalidInput` and nothing is sent; the
    /// adapter's `notify` module checks it. Control characters in `title` and `body` are
    /// never written raw: each is replaced by U+FFFD, so callers need not clean the text.
    /// While the terminal is not reading nothing is sent or kept, and the call fails with
    /// `io::ErrorKind::WouldBlock`.
    fn notify(&mut self, n: &Notification) -> io::Result<()>;

    /// Whether the terminal is reading: false once a write to it has been under way for
    /// longer than a terminal that reads ever needs. While false there is no use in composing
    /// a frame, and a notification is refused. The default says it always is.
    fn keeping_up(&mut self) -> bool {
        true
    }

    /// Whether a `present` now would take its frame, no earlier write being under way. The
    /// default says it would.
    fn ready(&mut self) -> bool {
        true
    }

    /// Asks for the window holding `pid` to get focus. Returns at once. Every call yields
    /// exactly one `Input::Switched` for `pid` from a later `poll_input`, never none and never
    /// two: `Ok` once the window has focus, otherwise `Err` with plain words. While
    /// `remote_status` is `Some` it is normally `Err`, but a session whose own kitty instance
    /// listens can still be switched to.
    fn focus_session(&mut self, pid: u32);

    /// Asks which of `pids` sit in the focused window. Returns at once; the answer arrives
    /// from a later `poll_input` as `Input::Focused`. At most one question is in flight: a
    /// call made while one is pending is dropped, and the answer that arrives covers only the
    /// pending call's pids. While `remote_status` is `Some` an answer may never come, so
    /// callers wait with a deadline of their own.
    fn request_focused(&mut self, pids: &[u32]);

    /// Asks whether the app's own window is out of sight behind another tab. Returns at once;
    /// the answer arrives from a later `poll_input` as `Input::Visibility`. At most one
    /// question is in flight: a call made while one is pending is dropped. A terminal that
    /// cannot tell may never answer, which is what the default does.
    fn request_visibility(&mut self) {}

    /// Whether another session's window can be read and typed into at all. The default says
    /// it cannot, and then the next five calls do nothing.
    fn reaches_screens(&self) -> bool {
        false
    }

    /// Asks what the window of `pid` shows. Returns at once; one `Input::Screen` for `pid`
    /// answers from a later `poll_input`. The text is never kept by the terminal.
    fn request_screen(&mut self, _pid: u32) {}

    /// Sends `what` to the window of `pid` that gave the screen numbered `window`
    /// ([`ScreenText::window`]), and to no other, after making sure `pid` is still in its
    /// foreground. Returns at once. What is sent keeps the order of the calls and is sent at
    /// most once; an `Input::SendFailed` follows for what was not sent, and then nothing more
    /// goes to that window number.
    fn send_typed(&mut self, _pid: u32, _window: u64, _what: Typed) {}

    /// Asks the program in the window of `pid` to scroll its own view by `step`, under the
    /// rules of [`Terminal::send_typed`]; steps still waiting may go as one. Nothing is asked
    /// of a window that is not on the alternate screen. A window scrolled this way is put back
    /// to its live end before it is forgotten.
    ///
    /// Gives the step's ticket, above every one given before: a screen whose
    /// [`ScreenText::after`] has reached it was read after the step.
    fn scroll_screen(&mut self, _pid: u32, _window: u64, _step: Scroll) -> u64 {
        0
    }

    /// Whether the keys that follow are for another window: every control key is then told
    /// apart and a paste comes whole. Must be false again as soon as they are the app's.
    fn set_typing(&mut self, _typing: bool) {}

    /// The screen is no longer shown: the window is forgotten.
    fn close_screen(&mut self) {}

    /// `None` while switching windows works; otherwise plain words, fit to show as a notice,
    /// saying why it does not.
    fn remote_status(&self) -> Option<String>;

    /// Whether this is a terminal in which switching windows can work at all. Fixed for the
    /// life of the value; the default says it is.
    fn switches_windows(&self) -> bool {
        true
    }

    /// The number of the first SIGTERM, SIGHUP or SIGQUIT seen, or `None` while none has
    /// arrived. Once a number has been answered it stays the answer, whatever arrives next;
    /// when two of different kinds arrive before any call, the later may be answered. The app
    /// is then to stop and return normally, so that dropping the terminal puts it back, and
    /// then end the process as the signal asked (`end_by_signal`).
    fn signalled(&self) -> Option<i32>;
}

/// What opening the terminal needs from the edge of the program, so that nothing below it
/// reads the process environment or asks whether a stream is a terminal.
#[derive(Clone, Copy, Debug)]
pub struct OpenArgs<'a> {
    /// The process environment.
    pub env: &'a BTreeMap<String, String>,
    /// The user id this process runs as.
    pub own_uid: u32,
    /// Whether standard input is a terminal.
    pub stdin_tty: bool,
    /// Whether standard output is a terminal.
    pub stdout_tty: bool,
}

/// Opens the terminal: raw mode on the full screen, standard input read on a thread of its
/// own, remote calls on a worker, and a panic hook that puts the terminal back before the
/// panic message is written. Refuses with `ErrorKind::Unsupported` unless both standard input
/// and standard output are terminals; fails when `stty` cannot be found or run.
pub fn open(args: &OpenArgs) -> io::Result<Box<dyn Terminal>> {
    if !(args.stdin_tty && args.stdout_tty) {
        let words = "ccworld needs a terminal on standard input and standard output";
        return Err(io::Error::new(io::ErrorKind::Unsupported, words));
    }
    let path = args.env.get("PATH").map(String::as_str);
    let stty = || tty::SttyRunner::locate(path, &|p| p.is_file());
    let (tx, incoming) = std::sync::mpsc::channel();
    let bytes = tx.clone();
    tty::spawn_reader(io::stdin(), move |b| {
        bytes
            .send(kitty::Incoming::Bytes(b, std::time::Instant::now()))
            .is_ok()
    })?;
    let remote = worker::system_parts(args.env, args.own_uid, tx);
    let procs = Box::new(worker::system_processes(args.env));
    let porthole = porthole::system_parts(args.env, &remote, procs);
    let porthole = porthole::Porthole::new(porthole);
    let worker = worker::Worker::spawn(remote);
    let parts = kitty::Parts::stdout(incoming, Box::new(stty()?))?;
    let term = kitty::Kitty::start(parts)?.with_host(host::Host::of(args.env))?;
    term.install_panic_hook(stty()?);
    Ok(Box::new(term.with_worker(worker).with_porthole(porthole)))
}

#[cfg(test)]
mod tests {
    use super::{Caps, Cell, Frame, Input, Notification, PresentStats, Terminal};
    use std::io;
    use std::time::Duration;

    #[derive(Default)]
    struct Echo {
        queued: Vec<Input>,
    }

    impl Terminal for Echo {
        fn size(&self) -> (u16, u16) {
            (272, 80)
        }
        fn caps(&self) -> Caps {
            Caps { text_scale: true }
        }
        fn poll_input(&mut self, _timeout: Duration) -> Vec<Input> {
            std::mem::take(&mut self.queued)
        }
        fn present(&mut self, _frame: &Frame) -> io::Result<()> {
            Ok(())
        }
        fn notify(&mut self, _n: &Notification) -> io::Result<()> {
            Ok(())
        }
        fn focus_session(&mut self, pid: u32) {
            let result = Ok(());
            self.queued.push(Input::Switched { pid, result });
        }
        fn request_focused(&mut self, pids: &[u32]) {
            let pids = pids.to_vec();
            self.queued.push(Input::Focused { pids });
        }
        fn remote_status(&self) -> Option<String> {
            None
        }
        fn signalled(&self) -> Option<i32> {
            None
        }
    }

    #[test]
    fn a_terminal_can_be_driven_through_a_box() {
        let mut t: Box<dyn Terminal> = Box::new(Echo::default());
        assert_eq!(t.size(), (272, 80));
        assert!(t.caps().text_scale);
        assert_eq!(t.remote_status(), None);
        assert_eq!(t.signalled(), None);
        assert_eq!(t.last_present(), PresentStats::default());
        assert_eq!(t.cell_pixels(), None);
        t.set_sprites(Vec::new());
        t.present(&Frame::new(2, 1, Cell::Covered)).unwrap();
        let (id, title, body) = (String::new(), String::new(), String::new());
        t.notify(&Notification { id, title, body }).unwrap();
        t.focus_session(7);
        t.request_focused(&[1, 2]);
        let (pid, result) = (7, Ok(()));
        let switched = Input::Switched { pid, result };
        let focused = Input::Focused { pids: vec![1, 2] };
        assert_eq!(t.poll_input(Duration::ZERO), vec![switched, focused]);
        assert_eq!(t.poll_input(Duration::ZERO), Vec::<Input>::new());
    }

    #[test]
    fn caps_default_to_nothing_supported() {
        assert_eq!(Caps::default(), Caps { text_scale: false });
    }
}
