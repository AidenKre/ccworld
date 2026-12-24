//! Runs kitty remote calls on a worker thread, so a frame never waits on a socket: window
//! switches, the focused-window check and the check whether this process's own tab is hidden,
//! each under one overall deadline. The last asks the main socket and has no backoff: it is
//! only asked for while ccworld's window is without focus. A focus check
//! reads each pid's kitty environment once and keeps it while the pid is asked about. It
//! asks when the processes started only if kitty does not list some pid in the window its
//! environment names (`listed`), and reads an environment again when that time has changed,
//! so a pid reused elsewhere is read again; a switch always reads it and stores what it read.
//!
//! Every session is reached through its own kitty instance (`locate::instance_socket`), and
//! through the main socket only when its own cannot be used. A failed focus check silences
//! focus checks for `BACKOFF_START`, doubling up to `BACKOFF_MAX`; a switch is always tried.
//!
//! Must not know: the app's types.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::Input;
use crate::kitty::Incoming;
use crate::locate::{
    KittyEnv, ProcessInfo, SystemProcesses, instance_socket, kitty_env, tab_hidden, window_for,
};
use crate::rc::{self, Remote, find_socket};
use crate::tty::{find_program, run_with_deadline};
use listed::Lists;

mod listed;

#[cfg(test)]
mod hidden_tests;
#[cfg(test)]
mod listed_tests;
#[cfg(test)]
mod stop_tests;
#[cfg(test)]
mod system_tests;
#[cfg(test)]
mod tests;

/// The overall deadline of one focus check, `ls` calls included.
pub const FOCUS_DEADLINE: Duration = Duration::from_millis(250);
/// The overall deadline of one switch: `ls`, the parent walk and `focus-window` together.
/// The walk alone may take up to a second (`locate`), so this leaves the calls room.
pub const SWITCH_DEADLINE: Duration = Duration::from_secs(2);
/// How long focus checks are skipped after the first failure.
pub const BACKOFF_START: Duration = Duration::from_secs(30);
/// The longest focus checks are ever skipped for.
pub const BACKOFF_MAX: Duration = Duration::from_secs(300);

/// Said when ccworld runs in a kitty that does not listen: remote control switched on in
/// `kitty.conf` takes effect only once kitty restarts.
pub const RESTART: &str =
    "Enter cannot switch windows: restart kitty with remote control on (see `ccworld setup`)";

/// Said when a switch finds no window for the pid.
const NO_WINDOW: &str = "cannot find the kitty window of this session";

/// Said when the worker thread is not running.
const STOPPED: &str = "Enter cannot switch windows: the remote control thread stopped";

/// How long `ps -p` may take to say whether a kitty is alive.
const ALIVE_DEADLINE: Duration = Duration::from_secs(1);

/// What `Worker::spawn` needs; tests hand in fakes for every piece.
pub struct WorkerParts {
    /// The overall deadline of a focus check; `FOCUS_DEADLINE` outside tests.
    pub focus_deadline: Duration,
    /// The overall deadline of a switch; `SWITCH_DEADLINE` outside tests.
    pub switch_deadline: Duration,
    /// The main socket, used for a session whose own cannot be, or why there is none. The
    /// error is the first `status`.
    pub remote: Result<Remote, String>,
    /// The `TMPDIR` that `<TMPDIR>/kitty-<KITTY_PID>` sockets are looked for in.
    pub tmpdir: PathBuf,
    /// Reads other processes' environments and parents. `Sync` so that a switch can lend it
    /// to the parent walk behind a `StopAt`.
    pub procs: Box<dyn ProcessInfo + Sync>,
    /// The user id a socket must belong to.
    pub own_uid: u32,
    /// Where answers go, as `Incoming::Reply`.
    pub reply: Sender<Incoming>,
    /// The clock the backoff is measured by.
    pub now: Box<dyn Fn() -> Instant + Send>,
}

/// One queued remote call.
enum Request {
    /// Focus the window of this pid.
    Switch(u32),
    /// Which of these pids sit in the focused window.
    Focused(Vec<u32>),
    /// Whether this process's own tab is behind another.
    Hidden,
}

/// The handle to the worker thread. Dropping it stops the thread once its current call ends.
pub struct Worker {
    /// Queues calls for the thread.
    requests: Sender<Request>,
    /// Answers a switch itself when the thread is gone.
    reply: Sender<Incoming>,
    /// True once the thread has emptied its queue for the last time; `switch` sends only
    /// while it is false, holding the lock.
    ended: Arc<Mutex<bool>>,
    /// `None` while switching works, else why not.
    status: Arc<Mutex<Option<String>>>,
    /// Set while a focus check is queued or running.
    in_flight: Arc<AtomicBool>,
    /// Set while a hidden-tab check is queued or running.
    asking_hidden: Arc<AtomicBool>,
}

impl Worker {
    /// Starts the thread. If it cannot start, or once it has stopped, every switch is
    /// answered with `STOPPED`.
    pub fn spawn(parts: WorkerParts) -> Worker {
        let status = Arc::new(Mutex::new(parts.remote.as_ref().err().cloned()));
        let in_flight = Arc::new(AtomicBool::new(false));
        let asking_hidden = Arc::new(AtomicBool::new(false));
        let (requests, rx) = mpsc::channel();
        let reply = parts.reply.clone();
        let ended = Arc::new(Mutex::new(false));
        let state = State {
            parts,
            ended: Arc::clone(&ended),
            in_hand: None,
            status: Arc::clone(&status),
            in_flight: Arc::clone(&in_flight),
            asking_hidden: Arc::clone(&asking_hidden),
            envs: HashMap::new(),
            backoff: BACKOFF_START,
            quiet_until: None,
            requests: rx,
        };
        let started = thread::Builder::new()
            .name("ccworld-remote".to_string())
            .spawn(move || state.run());
        if started.is_err() {
            set(&status, Some(STOPPED.to_string()));
        }
        Worker {
            requests,
            reply,
            ended,
            status,
            in_flight,
            asking_hidden,
        }
    }

    /// Queues a switch to the window of `pid`; exactly one `Input::Switched` for it follows,
    /// `STOPPED` if the thread ends before it gets to the switch.
    pub fn switch(&self, pid: u32) {
        // Sent under the lock the thread's end takes before it empties the queue, so a
        // switch is either queued while the thread still means to look at the queue, or
        // refused here.
        let queued = {
            let ended = self.ended.lock().unwrap_or_else(PoisonError::into_inner);
            !*ended && self.requests.send(Request::Switch(pid)).is_ok()
        };
        if !queued {
            let result = Err(STOPPED.to_string());
            self.reply
                .send(Incoming::Reply(Input::Switched { pid, result }))
                .ok();
        }
    }

    /// Queues a focus check of `pids`, answered by one `Input::Focused`, empty when no pid can
    /// be reached. Dropped while one is in flight or once the thread has stopped.
    pub fn ask_focused(&self, pids: &[u32]) {
        if self.in_flight.swap(true, Ordering::SeqCst) {
            return;
        }
        if self.requests.send(Request::Focused(pids.to_vec())).is_err() {
            self.in_flight.store(false, Ordering::SeqCst);
        }
    }

    /// Queues a check of whether this process's tab is hidden, answered by one
    /// `Input::Visibility`. Dropped while one is in flight or once the thread has stopped.
    pub fn ask_hidden(&self) {
        // A failed send leaves the flag set, which is right: no thread will ever answer.
        if !self.asking_hidden.swap(true, Ordering::SeqCst) {
            self.requests.send(Request::Hidden).ok();
        }
    }

    /// `None` while some route to kitty works, else plain words saying why not: `STOPPED` once
    /// the thread has stopped; the main socket's error while there is no main socket and no
    /// pid asked about last, or switched to since, has a socket of its own.
    pub fn status(&self) -> Option<String> {
        self.status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// Replaces the status.
fn set(status: &Mutex<Option<String>>, value: Option<String>) {
    *status.lock().unwrap_or_else(PoisonError::into_inner) = value;
}

/// The time left before `end`; none when there is no `end`.
fn left(end: Option<Instant>) -> Duration {
    end.map_or(Duration::ZERO, |e| {
        e.saturating_duration_since(Instant::now())
    })
}

/// The worker thread's own state.
struct State {
    /// What it was started with.
    parts: WorkerParts,
    /// Shared with `Worker::switch`.
    ended: Arc<Mutex<bool>>,
    /// The switch being made, which a panic would otherwise leave unanswered.
    in_hand: Option<u32>,
    /// Shared with `Worker::status`.
    status: Arc<Mutex<Option<String>>>,
    /// Shared with `Worker::ask_focused`.
    in_flight: Arc<AtomicBool>,
    /// Shared with `Worker::ask_hidden`.
    asking_hidden: Arc<AtomicBool>,
    /// Each pid's process start time (`None` when unknown) and kitty environment, written by a
    /// focus check or a switch and kept while the pid is in every focus check.
    envs: HashMap<u32, (Option<String>, KittyEnv)>,
    /// How long the next failed focus check silences focus checks.
    backoff: Duration,
    /// Focus checks are answered empty without a call until then.
    quiet_until: Option<Instant>,
    /// The queue, last so that it is dropped after `parts`: until then a switch can still be
    /// sent into it, which is what `ended` guards against.
    requests: Receiver<Request>,
}

impl Drop for State {
    fn drop(&mut self) {
        // Also reached when the thread panics: the app then sees the remote as off rather
        // than waiting for an answer that never comes. The lock is held through the
        // emptying, so a switch sent before it is answered here and one after it by
        // `Worker::switch`.
        let mut ended = self.ended.lock().unwrap_or_else(PoisonError::into_inner);
        *ended = true;
        let queued = self.requests.try_iter().filter_map(|r| match r {
            Request::Switch(pid) => Some(pid),
            _ => None,
        });
        for pid in self.in_hand.take().into_iter().chain(queued) {
            let result = Err(STOPPED.to_string());
            let input = Input::Switched { pid, result };
            self.parts.reply.send(Incoming::Reply(input)).ok();
        }
        self.in_flight.store(false, Ordering::SeqCst);
        set(&self.status, Some(STOPPED.to_string()));
    }
}

impl State {
    fn run(mut self) {
        while let Ok(request) = self.requests.recv() {
            let input = match request {
                Request::Switch(pid) => {
                    self.in_hand = Some(pid);
                    let result = self.switch(pid);
                    Input::Switched { pid, result }
                }
                Request::Focused(pids) => {
                    let pids = self.focused(&pids);
                    // Cleared before the answer goes, so the next ask is never dropped.
                    self.in_flight.store(false, Ordering::SeqCst);
                    Input::Focused { pids }
                }
                Request::Hidden => {
                    let hidden = self.hidden();
                    self.asking_hidden.store(false, Ordering::SeqCst);
                    Input::Visibility { hidden }
                }
            };
            let p = &self.parts;
            let own = |e: &KittyEnv| instance_socket(e, &p.tmpdir, p.own_uid).is_some();
            let routed = self.envs.values().any(|(_, e)| own(e));
            set(&self.status, p.remote.clone().err().filter(|_| !routed));
            self.in_hand = None;
            if self.parts.reply.send(Incoming::Reply(input)).is_err() {
                return;
            }
        }
    }

    /// `pid`'s kitty environment for a focus check: the one kept by an earlier check or switch
    /// while `started` is the start time kept with it, else read now and kept with `started`.
    fn env(&mut self, pid: u32, started: Option<String>) -> KittyEnv {
        match self.envs.get(&pid) {
            Some((kept, env)) if *kept == started => env.clone(),
            _ => self.read_env(pid, started),
        }
    }

    /// Reads `pid`'s kitty environment and keeps it with `started`, which must be read first:
    /// a pid reused between the two reads then only costs one more read.
    fn read_env(&mut self, pid: u32, started: Option<String>) -> KittyEnv {
        let env = kitty_env(pid, self.parts.procs.as_ref());
        self.envs.insert(pid, (started, env.clone()));
        env
    }

    /// The start times of `pids`, read by `end`.
    fn started(&self, pids: &[u32], end: Option<Instant>) -> HashMap<u32, String> {
        let by = end.unwrap_or_else(Instant::now);
        self.parts.procs.started(pids, by)
    }

    /// The socket of `env`'s own kitty with `env` as it is, else the main socket with
    /// `window_id` dropped: window ids are counted per instance, and the main socket may
    /// belong to another, so the window is found by pid instead.
    fn route(&self, env: &KittyEnv) -> Result<(Remote, KittyEnv), String> {
        let p = &self.parts;
        if let Some(path) = instance_socket(env, &p.tmpdir, p.own_uid) {
            return Ok((Remote::new(path, p.own_uid), env.clone()));
        }
        let mut env = env.clone();
        env.window_id = None;
        Ok((p.remote.clone()?, env))
    }

    fn switch(&mut self, pid: u32) -> Result<(), String> {
        let end = Instant::now().checked_add(self.parts.switch_deadline);
        // Read afresh: a pid that exited may belong to another session now, and no focus
        // check prunes the cache while no ship is Done.
        let started = self.started(&[pid], end).remove(&pid);
        let env = self.read_env(pid, started);
        let (remote, env) = self.route(&env)?;
        let id = if let Some(id) = env.window_id {
            id
        } else {
            let windows = remote.ls(left(end))?;
            let walk = StopAt {
                procs: self.parts.procs.as_ref(),
                kitty: env.kitty_pid,
                end,
            };
            window_for(pid, &env, &windows, Some(&walk))
                .ok_or(NO_WINDOW)?
                .window_id
        };
        remote.focus_window(id, left(end))
    }

    /// `tab_hidden` for this process, as the main socket's `ls` has it; false without a socket
    /// or an answer. A main socket of another kitty holds no window of this pid.
    fn hidden(&self) -> bool {
        let Ok(remote) = &self.parts.remote else {
            return false;
        };
        let windows = remote.ls(self.parts.focus_deadline);
        windows.is_ok_and(|w| tab_hidden(std::process::id(), &w))
    }

    /// Those of `pids` whose window has focus, asking each kitty instance for its `ls` once.
    /// Forgets the environments of pids not in `pids`. Empty without a call while quiet.
    fn focused(&mut self, pids: &[u32]) -> Vec<u32> {
        self.envs.retain(|pid, _| pids.contains(pid));
        let now = (self.parts.now)();
        if self.quiet_until.is_some_and(|until| now < until) {
            return Vec::new();
        }
        let end = Instant::now().checked_add(self.parts.focus_deadline);
        let mut lists = Lists::new(end);
        // Read when a pid first needs it, not before: the instances are then asked in pid
        // order, so a hung one takes the deadline only from the pids after its own.
        let mut started = None;
        let mut found = Vec::new();
        // Only the instance a pid ends up routed to counts: the one an earlier holder of a
        // reused pid was in may be gone, and must not silence the checks.
        let mut failed = false;
        for &pid in pids {
            let focused = if let Some(focused) = self.listed(pid, &mut lists) {
                focused
            } else {
                let started = started.get_or_insert_with(|| self.started(pids, end));
                let env = self.env(pid, started.remove(&pid));
                let Ok((remote, env)) = self.route(&env) else {
                    continue;
                };
                let windows = lists.of(&remote);
                failed |= windows.is_none();
                windows
                    .and_then(|w| window_for(pid, &env, w, None))
                    .is_some_and(|r| r.focused)
            };
            if focused {
                found.push(pid);
            }
        }
        if failed {
            self.quiet_until = now.checked_add(self.backoff);
            self.backoff = self.backoff.saturating_mul(2).min(BACKOFF_MAX);
        } else {
            self.backoff = BACKOFF_START;
        }
        found
    }
}

/// The process table as the parent walk of a switch sees it: the session's own `kitty` has
/// no parent, and no step runs past the switch's `end`. A walk that leaves that kitty can
/// only reach the window that launched it, in another instance, never the session's own
/// window.
///
/// The kitty comes from `KITTY_PID`. When that is missing or unparsable, `kitty` is `None`,
/// nothing is stopped, and the walk acts as it would without a `StopAt` and can still match
/// across instances. A wrong number only ends the walk early (no window found), never at a
/// wrong window.
struct StopAt<'a> {
    /// The real table.
    procs: &'a (dyn ProcessInfo + Sync),
    /// The pid of the kitty the session runs in, when known.
    kitty: Option<u32>,
    /// The switch's deadline; `None` leaves each step the walk's own.
    end: Option<Instant>,
}

impl ProcessInfo for StopAt<'_> {
    fn environ(&self, pid: u32) -> Option<String> {
        self.procs.environ(pid)
    }

    fn parent(&self, pid: u32, end: Instant) -> Option<u32> {
        self.procs
            .parent(pid, self.end.map_or(end, |own| own.min(end)))
            .filter(|&parent| Some(parent) != self.kitty)
    }
}

/// Whether the process `pid` runs: `<proc_root>/<pid>` exists, or without a `/proc`,
/// `<ps> -p <pid>` succeeds. With neither, no process is known to run.
pub fn kitty_alive(pid: u32, proc_root: Option<&Path>, ps: Option<&Path>) -> bool {
    match (proc_root, ps) {
        (Some(root), _) => root.join(pid.to_string()).exists(),
        (None, Some(ps)) => {
            let args = ["-p", &pid.to_string()];
            run_with_deadline(&ps.to_string_lossy(), &args, false, ALIVE_DEADLINE).is_ok()
        }
        (None, None) => false,
    }
}

/// The `ps` on `env`'s PATH, by absolute path (ADR 0023).
pub(crate) fn ps_on_path(env: &BTreeMap<String, String>) -> Option<PathBuf> {
    find_program("ps", env.get("PATH").map(String::as_str), &|p| p.is_file())
}

/// The process table of the real machine: `/proc` when it exists, else the `ps` on `env`'s
/// PATH.
pub(crate) fn system_processes(env: &BTreeMap<String, String>) -> SystemProcesses {
    SystemProcesses::new(Path::new("/proc").is_dir(), ps_on_path(env).as_deref())
}

/// The parts for the real machine: the main socket (`rc::find_socket`, its error in words fit
/// for a notice) and `TMPDIR` from `env` (`/tmp` when absent), `/proc` when it exists, else
/// the `ps` on `env`'s PATH, and the real clock.
pub fn system_parts(
    env: &BTreeMap<String, String>,
    own_uid: u32,
    reply: Sender<Incoming>,
) -> WorkerParts {
    let proc_root = Some(Path::new("/proc")).filter(|p| p.is_dir());
    let ps = ps_on_path(env);
    let ps = ps.as_deref();
    let has = |name: &str| env.contains_key(name);
    let remote = find_socket(env, own_uid, &|pid| kitty_alive(pid, proc_root, ps)).map_err(|e| {
        if has("KITTY_WINDOW_ID") && !has("KITTY_LISTEN_ON") && !has("CCWORLD_KITTY_SOCKET") {
            RESTART.to_string()
        } else if e == rc::NOT_FOUND {
            format!(
                "Enter cannot switch windows: {e}; `ccworld setup` shows what to add to kitty.conf"
            )
        } else {
            format!("Enter cannot switch windows: {e}")
        }
    });
    WorkerParts {
        focus_deadline: FOCUS_DEADLINE,
        switch_deadline: SWITCH_DEADLINE,
        remote: remote.map(|path| Remote::new(path, own_uid)),
        tmpdir: PathBuf::from(env.get("TMPDIR").map_or("/tmp", String::as_str)),
        procs: Box::new(system_processes(env)),
        own_uid,
        reply,
        now: Box::new(Instant::now),
    }
}
