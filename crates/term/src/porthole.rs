//! Another session's window, read on a thread of its own, so that a frame never waits on
//! kitty and a read never waits behind a focus check or a window switch. The thread starts at
//! the first request: a porthole never opened costs nothing.
//!
//! The thread is bound to at most one window at a time. It binds as it reads, to the window
//! whose foreground holds the pid asked about, and gives each binding a new number. Before
//! every read it asks kitty for that window again and goes on only while the pid is still in
//! its foreground, so that no other program's screen is shown. Any failure drops the binding.
//!
//! What it reads is passed on and not kept, logged or put into an error: every failure is one
//! of the fixed sentences below.
//!
//! Must not know: the app's types.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use crate::Input;
use crate::kitty::Incoming;
use crate::locate::{ProcessInfo, instance_socket, kitty_env};
use crate::ls::OsWindow;
use crate::pane::{ScreenText, parse_screen};
use crate::rc::Remote;

#[cfg(test)]
mod tests;

/// The longest one read may take, the check of the window included.
pub const DEADLINE: Duration = Duration::from_millis(500);

/// Said when no socket leads to the session's kitty.
pub const REMOTE_IS_OFF: &str = "kitty remote control is off";
/// Said when no window of that kitty has the session in its foreground.
pub const NO_WINDOW: &str = "cannot find this session's window";
/// Said when the bound window is gone or has another program in front.
pub const WINDOW_GONE: &str = "the window is gone, or the session is no longer in it";
/// Said when kitty does not answer a read of a window just found.
pub const NO_ANSWER: &str = "kitty did not answer";
/// Said when the thread cannot be started or has stopped.
const STOPPED: &str = "the remote control thread stopped";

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
}

/// One queued job.
enum Request {
    Read(u32),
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

/// The window the thread reads.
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
}

impl State {
    fn run(mut self, requests: &Receiver<Request>) {
        while let Ok(request) = requests.recv() {
            match request {
                Request::Read(pid) => {
                    let input = self.read(pid);
                    if self.parts.reply.send(Incoming::Reply(input)).is_err() {
                        return;
                    }
                }
                Request::Close => self.bound = None,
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
    }
}
