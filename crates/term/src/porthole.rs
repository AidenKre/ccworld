//! Another session's window, read, scrolled and typed into, on a thread of its own, so that a frame
//! never waits on kitty and a key never waits behind a focus check or a window switch. The
//! thread starts at the first request: a porthole never opened costs nothing.
//!
//! The thread is bound to at most one window at a time. It binds as it reads, to the window
//! whose foreground holds the pid asked about, and gives each binding a new number. Before
//! every read and every send it asks kitty for that window again and goes on only while the
//! pid is still in its foreground, so that what is typed reaches that program and no shell
//! left behind by it. A send names the number of the screen it was typed at and is refused for
//! any other. Any failure drops the binding, which refuses every send still queued for it;
//! nothing is ever tried twice.
//!
//! After a send it reads again by itself, soon and at short steps, until the screen shows a
//! change.
//!
//! The program in the window is asked to scroll only while the window is on the alternate
//! screen, and steps still waiting go as one send. A window this scrolled is put back to its
//! live end, once, before it is let go.
//!
//! What it reads is passed on and not kept, logged or put into an error: every failure is one
//! of the fixed sentences below.
//!
//! Must not know: the app's types.

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::kitty::Incoming;
use crate::locate::ProcessInfo;
use crate::rc::Remote;
use crate::{Input, Key};
use bound::State;

mod bound;
mod echo;
mod scroll;
pub use scroll::Scroll;

#[cfg(test)]
mod tests;

/// The longest one read or one send may take, the check of the window included.
pub const DEADLINE: Duration = Duration::from_millis(500);
/// How long after a send the screen is read the last time of those made by itself, so that the
/// program has drawn it; earlier reads come at short steps until it has.
pub const SETTLE: Duration = Duration::from_millis(60);
/// The most bytes of one paste sent: kitty drops a command over 64 KiB, and base64 takes a
/// third more.
pub const MAX_PASTE: usize = 32 << 10;

/// Said when no socket leads to the session's kitty.
pub const REMOTE_IS_OFF: &str = "kitty remote control is off";
/// Said when no window of that kitty has the session in its foreground.
pub const NO_WINDOW: &str = "cannot find this session's window";
/// Said when the bound window is gone or has another program in front.
pub const WINDOW_GONE: &str = "the window is gone, or the session is no longer in it";
/// Said when kitty does not answer a read or a send of a window just found.
pub const NO_ANSWER: &str = "kitty did not answer";
/// Said when a send names another window than the one bound.
pub const MOVED: &str = "the session's window changed";
/// Said for a paste over [`MAX_PASTE`].
pub const PASTE_TOO_LONG: &str = "that paste is too long to send";
/// Said when the thread cannot be started or has stopped.
const STOPPED: &str = "the remote control thread stopped";

/// Something a person typed, for another window. `Debug` shows its kind alone.
#[derive(Clone, PartialEq, Eq)]
pub enum Typed {
    /// One key.
    Key(Key),
    /// A paste, whole, with its newlines and tabs and no other control character.
    Paste(String),
    /// A mouse button going down or up on a cell. Sent only while the window is on the
    /// alternate screen, where a program that reads the mouse is taken to be, and only for a
    /// cell the window has.
    Click {
        /// The cell as (column, row) of the window's screen, counted from 0.
        at: (u16, u16),
        /// The button's code, as [`crate::MouseAction`] has it.
        button: u8,
        /// Down, or up.
        pressed: bool,
    },
}

impl std::fmt::Debug for Typed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Typed::Key(_) => "Key(..)",
            Typed::Paste(_) => "Paste(..)",
            Typed::Click { .. } => "Click(..)",
        })
    }
}

/// What the thread is built from; tests hand in fakes for every piece.
pub struct PortholeParts {
    /// The main socket, used for a session whose own cannot be.
    pub remote: Option<Remote>,
    /// The `TMPDIR` that `<TMPDIR>/kitty-<KITTY_PID>` sockets are looked for in.
    pub tmpdir: PathBuf,
    /// Reads a session's environment.
    pub procs: Box<dyn ProcessInfo>,
    /// The user id a socket must belong to.
    pub own_uid: u32,
    /// Where answers go, as `Incoming::Reply`.
    pub reply: Sender<Incoming>,
    /// [`DEADLINE`] outside tests.
    pub deadline: Duration,
    /// [`SETTLE`] outside tests.
    pub settle: Duration,
}

/// One queued job.
enum Request {
    Read(u32),
    Send {
        pid: u32,
        window: u64,
        what: Typed,
    },
    Scroll {
        pid: u32,
        window: u64,
        step: Scroll,
        ticket: u64,
    },
    /// Forget the window.
    Close,
}

/// The handle to the thread. Dropping it stops the thread; if a scroll was ever asked, it
/// waits for the thread to put the window back first, each call under its deadline.
pub struct Porthole {
    /// What the thread is started with, until it is.
    parts: Option<PortholeParts>,
    requests: Option<Sender<Request>>,
    reply: Sender<Incoming>,
    thread: Option<JoinHandle<()>>,
    /// Whether a window may have been scrolled, and so is owed its live end.
    scrolled: bool,
    /// The ticket of the latest scroll step.
    tickets: u64,
}

impl Drop for Porthole {
    fn drop(&mut self) {
        self.requests = None;
        if let Some(thread) = self.thread.take().filter(|_| self.scrolled) {
            thread.join().ok();
        }
    }
}

impl Porthole {
    /// A porthole that has started nothing yet.
    pub fn new(parts: PortholeParts) -> Porthole {
        let reply = parts.reply.clone();
        Porthole {
            parts: Some(parts),
            requests: None,
            reply,
            thread: None,
            scrolled: false,
            tickets: 0,
        }
    }

    /// Queues a read of the window of `pid`; one `Input::Screen` for it follows.
    pub fn read(&mut self, pid: u32) {
        if !self.queue(Request::Read(pid)) {
            let result = Err(STOPPED);
            self.answer(Input::Screen { pid, result });
        }
    }

    /// Queues `what` for the window of `pid` whose screen had the number `window`. Sent in the
    /// order queued; an `Input::SendFailed` follows for one that was not sent, and an
    /// `Input::Screen` once the queue has settled.
    pub fn send(&mut self, pid: u32, window: u64, what: Typed) {
        self.scrolled |= matches!(what, Typed::Key(Key::PageUp));
        if !self.queue(Request::Send { pid, window, what }) {
            let why = STOPPED;
            self.answer(Input::SendFailed { pid, why });
        }
    }

    /// Queues `step` for the window of `pid` whose screen had the number `window`, under the
    /// rules of [`Porthole::send`]. Nothing is sent to a window that is not on the alternate
    /// screen, nor a step towards the live end of one this never scrolled. Gives the step's
    /// ticket, as [`ScreenText::after`](crate::ScreenText::after) counts them.
    pub fn scroll(&mut self, pid: u32, window: u64, step: Scroll) -> u64 {
        self.scrolled = true;
        self.tickets += 1;
        let ticket = self.tickets;
        let request = Request::Scroll {
            pid,
            window,
            step,
            ticket,
        };
        if !self.queue(request) {
            let why = STOPPED;
            self.answer(Input::SendFailed { pid, why });
        }
        ticket
    }

    /// Forgets the window, if the thread was ever started.
    pub fn close(&mut self) {
        if self.requests.is_some() {
            self.queue(Request::Close);
        }
    }

    fn answer(&self, input: Input) {
        self.reply.send(Incoming::Reply(input)).ok();
    }

    /// Starts the thread if need be and hands it `request`; false if there is no thread.
    fn queue(&mut self, request: Request) -> bool {
        if let Some(parts) = self.parts.take() {
            let (tx, rx) = mpsc::channel();
            let state = State {
                parts,
                bound: None,
                last: 0,
                echo: echo::Echo::default(),
                waiting: VecDeque::new(),
                settling: VecDeque::new(),
                seen: 0,
            };
            let started = thread::Builder::new()
                .name("ccworld-porthole".to_string())
                .spawn(move || state.run(&rx));
            self.thread = started.ok();
            self.requests = self.thread.is_some().then_some(tx);
        }
        self.requests
            .as_ref()
            .is_some_and(|tx| tx.send(request).is_ok())
    }
}

/// The parts for the real machine: the main socket and `TMPDIR` as the worker found them
/// (`worker::system_parts`), and a process table of its own.
pub fn system_parts(
    env: &BTreeMap<String, String>,
    worker: &crate::worker::WorkerParts,
    procs: Box<dyn ProcessInfo>,
) -> PortholeParts {
    PortholeParts {
        remote: worker.remote.clone().ok(),
        tmpdir: PathBuf::from(env.get("TMPDIR").map_or("/tmp", String::as_str)),
        procs,
        own_uid: worker.own_uid,
        reply: worker.reply.clone(),
        deadline: DEADLINE,
        settle: SETTLE,
    }
}
