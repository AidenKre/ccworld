//! Another session's window, read and typed into, on a thread of its own, so that a frame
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
//! What it reads is passed on and not kept, logged or put into an error: every failure is one
//! of the fixed sentences below.
//!
//! Must not know: the app's types.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crate::kitty::Incoming;
use crate::locate::{ProcessInfo, instance_socket, kitty_env};
use crate::ls::OsWindow;
use crate::pane::{ScreenText, parse_screen};
use crate::rc::Remote;
use crate::{Input, Key};

#[cfg(test)]
mod tests;

/// The longest one read or one send may take, the check of the window included.
pub const DEADLINE: Duration = Duration::from_millis(500);
/// How long after a send the screen is read again, so that the program has drawn it.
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
}

impl std::fmt::Debug for Typed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Typed::Key(_) => "Key(..)",
            Typed::Paste(_) => "Paste(..)",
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
    /// Forget the window.
    Close,
}

/// The handle to the thread. Dropping it stops the thread once its current call ends.
pub struct Porthole {
    /// What the thread is started with, until it is.
    parts: Option<PortholeParts>,
    requests: Option<Sender<Request>>,
    reply: Sender<Incoming>,
}

impl Porthole {
    /// A porthole that has started nothing yet.
    pub fn new(parts: PortholeParts) -> Porthole {
        let reply = parts.reply.clone();
        Porthole {
            parts: Some(parts),
            requests: None,
            reply,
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
        if !self.queue(Request::Send { pid, window, what }) {
            let why = STOPPED;
            self.answer(Input::SendFailed { pid, why });
        }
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
                echo: None,
            };
            let started = thread::Builder::new()
                .name("ccworld-porthole".to_string())
                .spawn(move || state.run(&rx));
            self.requests = started.is_ok().then_some(tx);
        }
        self.requests
            .as_ref()
            .is_some_and(|tx| tx.send(request).is_ok())
    }
}

/// The window the thread reads and types into.
struct Bound {
    pid: u32,
    /// Kitty's id for the window.
    id: u64,
    remote: Remote,
    /// Which binding this is, as given out in [`ScreenText::window`].
    number: u64,
}

impl Bound {
    /// Whether kitty still has this window, with the pid in its foreground.
    fn holds_pid(&self, deadline: Duration) -> bool {
        let windows = self.remote.ls_window(self.id, deadline);
        windows.is_ok_and(|w| window_of(&w, self.pid, Some(self.id)).is_some())
    }
}

/// The id of the window, of `id` if given, that has `pid` in its foreground. A shell that has
/// taken the terminal back does not count, even in the window the session started in.
fn window_of(windows: &[OsWindow], pid: u32, id: Option<u64>) -> Option<u64> {
    let all = windows
        .iter()
        .flat_map(|os| &os.tabs)
        .flat_map(|tab| &tab.windows);
    all.filter(|w| id.is_none_or(|id| w.id == id))
        .find(|w| w.foreground_pids.contains(&pid))
        .map(|w| w.id)
}

/// The thread's own state.
struct State {
    parts: PortholeParts,
    bound: Option<Bound>,
    /// The number of the latest binding.
    last: u64,
    /// When to read the screen again after a send.
    echo: Option<Instant>,
}

impl State {
    fn run(mut self, requests: &Receiver<Request>) {
        loop {
            let request = match self.echo {
                None => requests.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(at) => requests.recv_timeout(at.saturating_duration_since(Instant::now())),
            };
            let answer = match request {
                Ok(Request::Read(pid)) => {
                    self.echo = None;
                    Some(self.read(pid))
                }
                Ok(Request::Send { pid, window, what }) => self
                    .send(pid, window, &what)
                    .err()
                    .map(|why| Input::SendFailed { pid, why }),
                Ok(Request::Close) => {
                    (self.bound, self.echo) = (None, None);
                    None
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.echo = None;
                    self.bound.as_ref().map(|b| b.pid).map(|pid| self.read(pid))
                }
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if let Some(input) = answer
                && self.parts.reply.send(Incoming::Reply(input)).is_err()
            {
                return;
            }
        }
    }

    /// The screen of `pid`'s window as an `Input::Screen`, binding to it first if need be.
    fn read(&mut self, pid: u32) -> Input {
        let result = self.screen(pid);
        if result.is_err() {
            self.bound = None;
        }
        Input::Screen { pid, result }
    }

    fn screen(&mut self, pid: u32) -> Result<ScreenText, &'static str> {
        let deadline = self.parts.deadline;
        match self.bound.take().filter(|b| b.pid == pid) {
            Some(bound) if bound.holds_pid(deadline) => self.bound = Some(bound),
            Some(_) => return Err(WINDOW_GONE),
            None => self.bound = Some(self.find(pid)?),
        }
        let bound = self.bound.as_ref().ok_or(NO_WINDOW)?;
        let text = bound.remote.screen_text(bound.id, deadline);
        let text = text.map_err(|_| NO_ANSWER)?;
        Ok(parse_screen(&text, bound.number))
    }

    /// The window that has `pid` in its foreground, in the session's own kitty if that
    /// listens, else in the main one.
    fn find(&mut self, pid: u32) -> Result<Bound, &'static str> {
        let p = &self.parts;
        let env = kitty_env(pid, p.procs.as_ref());
        let (remote, hint) = match instance_socket(&env, &p.tmpdir, p.own_uid) {
            Some(path) => (Remote::new(path, p.own_uid), env.window_id),
            // Window ids are counted per instance, and this may be another one.
            None => (p.remote.clone().ok_or(REMOTE_IS_OFF)?, None),
        };
        let named = hint.and_then(|id| {
            let windows = remote.ls_window(id, p.deadline).ok()?;
            window_of(&windows, pid, Some(id))
        });
        let id = if let Some(id) = named {
            id
        } else {
            let windows = remote.ls(p.deadline).map_err(|_| NO_ANSWER)?;
            window_of(&windows, pid, None).ok_or(NO_WINDOW)?
        };
        self.last += 1;
        Ok(Bound {
            pid,
            id,
            remote,
            number: self.last,
        })
    }

    /// Sends `what` to the window numbered `window`, after checking it again.
    fn send(&mut self, pid: u32, window: u64, what: &Typed) -> Result<(), &'static str> {
        let deadline = self.parts.deadline;
        let bound = self.bound.take();
        let bound = bound
            .filter(|b| b.pid == pid && b.number == window)
            .ok_or(MOVED)?;
        if !bound.holds_pid(deadline) {
            return Err(WINDOW_GONE);
        }
        let (remote, id) = (&bound.remote, bound.id);
        let sent = match what {
            Typed::Key(Key::Char(c)) if !c.is_control() => {
                remote.send_text(id, c.encode_utf8(&mut [0; 4]), false, deadline)
            }
            Typed::Key(key) => match key_name(*key) {
                Some(name) => remote.send_key(id, &name, deadline),
                None => Ok(()),
            },
            Typed::Paste(text) => {
                if text.len() > MAX_PASTE {
                    return Err(PASTE_TOO_LONG);
                }
                remote.send_text(id, &pasted(text), true, deadline)
            }
        };
        sent.map_err(|_| NO_ANSWER)?;
        self.bound = Some(bound);
        self.echo = Instant::now().checked_add(self.parts.settle);
        Ok(())
    }
}

/// `text` with no control character but newline, return and tab, so that nothing in it can
/// end the paste early or act as a command.
fn pasted(text: &str) -> String {
    let kept = |c: &char| !c.is_control() || matches!(c, '\n' | '\r' | '\t');
    text.chars().filter(kept).collect()
}

/// `key` as kitty names it; `None` for a character, which is sent as text, and for a control
/// key that is not a letter.
fn key_name(key: Key) -> Option<String> {
    let name = match key {
        Key::Enter => "enter",
        Key::Tab => "tab",
        Key::BackTab => "shift+tab",
        Key::Esc => "escape",
        Key::Backspace => "backspace",
        Key::Up => "up",
        Key::Down => "down",
        Key::Left => "left",
        Key::Right => "right",
        Key::PageUp => "page_up",
        Key::PageDown => "page_down",
        Key::End => "end",
        Key::CtrlC => "ctrl+c",
        Key::Ctrl(c) => return c.is_ascii_lowercase().then(|| format!("ctrl+{c}")),
        Key::Char(_) => return None,
    };
    Some(name.to_string())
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
