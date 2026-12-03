//! Finds the kitty window that holds a pid, and whether that window has focus.
//!
//! The method, cheapest first: `KITTY_WINDOW_ID` from the process's own environment; a
//! window whose root or foreground processes include the pid; the window whose shell is an
//! ancestor of the pid. A process's initial environment never changes, so a caller reads it
//! once per pid (`kitty_env`) and keeps the answer for the pid's life. The ancestor walk
//! spawns a process per step and belongs to an explicit switch only, never to the focus
//! check. A session inside tmux or screen is not found.
//!
//! Must not know: the app's types, how answers are cached, or the socket protocol.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::ls::{OsWindow, Window};
use crate::rc::trusted_socket;
use crate::tty::run_with_deadline;

#[cfg(test)]
mod tests;

/// How long one `ps` may take; it answers in milliseconds.
const PS_DEADLINE: Duration = Duration::from_secs(1);

/// The most parent steps the ancestor walk takes. A shell under a few wrappers is far closer;
/// the cap bounds the spawns when the pid is not in kitty at all.
pub const MAX_PARENT_STEPS: usize = 32;

/// What locating a window needs to know about other processes.
pub trait ProcessInfo: Send {
    /// The environment `pid` started with, as raw text: NUL-terminated `NAME=value` entries
    /// (Linux `/proc`), or `ps -E` output, the arguments followed by ` NAME=value` words
    /// (macOS). `None` when it cannot be read.
    fn environ(&self, pid: u32) -> Option<String>;

    /// The parent of `pid`, or `None` when it cannot be read.
    fn parent(&self, pid: u32) -> Option<u32>;
}

/// The machine's own process table: `/proc` where the system has it, else `ps`, each run
/// limited to one second. Reads only what any process of the same user may read.
#[derive(Debug)]
pub struct SystemProcesses {
    /// The `/proc` directory to read, or `None` to run `ps`.
    proc_root: Option<PathBuf>,
}

impl SystemProcesses {
    /// Reads `/proc` when `proc_exists`, else runs `ps`.
    pub fn new(proc_exists: bool) -> SystemProcesses {
        SystemProcesses {
            proc_root: proc_exists.then(|| PathBuf::from("/proc")),
        }
    }
}

impl ProcessInfo for SystemProcesses {
    fn environ(&self, pid: u32) -> Option<String> {
        match &self.proc_root {
            Some(root) => read_proc(root, pid, "environ"),
            None => ps(&["-E", "-ww", "-o", "command=", "-p", &pid.to_string()]),
        }
    }

    fn parent(&self, pid: u32) -> Option<u32> {
        match &self.proc_root {
            Some(root) => parse_proc_stat_ppid(&read_proc(root, pid, "stat")?),
            None => parse_ppid(&ps(&["-o", "ppid=", "-p", &pid.to_string()])?),
        }
    }
}

/// `<root>/<pid>/<file>` as text; the values looked for are ASCII, so lossy is enough.
fn read_proc(root: &Path, pid: u32, file: &str) -> Option<String> {
    let bytes = fs::read(root.join(pid.to_string()).join(file)).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn ps(args: &[&str]) -> Option<String> {
    run_with_deadline("ps", args, false, PS_DEADLINE).ok()
}

/// The value of the LAST ` NAME=value` word in `ps -E` output, running to the next
/// whitespace. `ps` prints the arguments before the environment, so an argument written to
/// look like the variable comes earlier and loses. A word that merely ends in `NAME=` does
/// not count. A value holding a space is cut at the space.
pub fn parse_ps_env(output: &str, name: &str) -> Option<String> {
    let key = format!(" {name}=");
    let start = output.rfind(&key)? + key.len();
    let value = output.get(start..)?.split(char::is_whitespace).next()?;
    Some(value.to_string())
}

/// The value of the first `NAME=value` entry in NUL-separated environment bytes, as
/// `/proc/<pid>/environ` holds them.
pub fn parse_environ(bytes: &[u8], name: &str) -> Option<String> {
    bytes.split(|&b| b == 0).find_map(|entry| {
        let value = entry.strip_prefix(name.as_bytes())?.strip_prefix(b"=")?;
        Some(String::from_utf8_lossy(value).into_owned())
    })
}

/// The parent pid printed by `ps -o ppid=`.
pub fn parse_ppid(ps_out: &str) -> Option<u32> {
    ps_out.trim().parse().ok()
}

/// The parent pid from `/proc/<pid>/stat`: the second field after the command name, which is
/// in parentheses and may hold spaces and `)` itself, hence the last `)`.
pub fn parse_proc_stat_ppid(stat: &str) -> Option<u32> {
    let (_, rest) = stat.rsplit_once(')')?;
    rest.split_whitespace().nth(1)?.parse().ok()
}

/// What a process's environment says about the kitty it runs in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KittyEnv {
    /// `KITTY_WINDOW_ID`: kitty's id for the window the process was started in.
    pub window_id: Option<u64>,
    /// `KITTY_LISTEN_ON`: the remote-control address of that kitty, untrusted as read.
    pub listen_on: Option<String>,
    /// `KITTY_PID`: that kitty's pid, which names its socket when `listen_on` cannot.
    pub kitty_pid: Option<u32>,
}

/// Reads `pid`'s kitty variables with exactly one `environ` call. Missing, unreadable or
/// malformed values are `None`.
pub fn kitty_env(pid: u32, procs: &dyn ProcessInfo) -> KittyEnv {
    let text = procs.environ(pid).unwrap_or_default();
    // Every /proc entry ends in NUL; ps output never holds one.
    let get = |name: &str| {
        if text.contains('\0') {
            parse_environ(text.as_bytes(), name)
        } else {
            parse_ps_env(&text, name)
        }
    };
    KittyEnv {
        window_id: get("KITTY_WINDOW_ID").and_then(|v| v.parse().ok()),
        listen_on: get("KITTY_LISTEN_ON"),
        kitty_pid: get("KITTY_PID").and_then(|v| v.parse().ok()),
    }
}

/// The socket of the kitty instance `env` came from, so each session is reached through its
/// own kitty: the path of a `unix:<path>` `listen_on`, else `<tmpdir>/kitty-<kitty_pid>`.
/// Each candidate must pass `trusted_socket` for `own_uid`; an abstract `unix:@name`, `fd:`
/// or `tcp:` address is never used.
pub fn instance_socket(env: &KittyEnv, tmpdir: &Path, own_uid: u32) -> Option<PathBuf> {
    let listen = env
        .listen_on
        .as_deref()
        .and_then(|a| a.strip_prefix("unix:"))
        .filter(|p| !p.starts_with('@'))
        .map(PathBuf::from);
    let by_pid = env.kitty_pid.map(|pid| tmpdir.join(format!("kitty-{pid}")));
    listen
        .into_iter()
        .chain(by_pid)
        .find(|p| trusted_socket(p, own_uid))
}

/// A located window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowRef {
    /// Kitty's id for the window, as `focus_window` takes it.
    pub window_id: u64,
    /// True only for the active window of the active tab of the focused OS window.
    pub focused: bool,
    /// The `listen_on` of the `KittyEnv` it was found with, untrusted as read.
    pub listen_on: Option<String>,
}

/// The window holding `pid`, given its `env` and the `ls` of the kitty instance it belongs
/// to. In order: `env.window_id`, focused as `windows` says, or unfocused when `windows` does
/// not hold it (it lives in another instance, reached through `listen_on`); else a window
/// whose root or foreground pids include `pid`; else, only when `procs` is `Some`, the window
/// whose root pid is reached within `MAX_PARENT_STEPS` parent steps, stopping at a repeat.
/// `None` when every step fails.
pub fn window_for(
    pid: u32,
    env: &KittyEnv,
    windows: &[OsWindow],
    procs: Option<&dyn ProcessInfo>,
) -> Option<WindowRef> {
    let (window_id, focused) = match env.window_id {
        Some(id) => find(windows, |w| w.id == id).unwrap_or((id, false)),
        None => find(windows, |w| {
            w.pid == Some(pid) || w.foreground_pids.contains(&pid)
        })
        .or_else(|| walk_up(pid, windows, procs?))?,
    };
    Some(WindowRef {
        window_id,
        focused,
        listen_on: env.listen_on.clone(),
    })
}

/// The window whose root pid is an ancestor of `pid`, as (id, focused).
fn walk_up(pid: u32, windows: &[OsWindow], procs: &dyn ProcessInfo) -> Option<(u64, bool)> {
    let mut seen = vec![pid];
    let mut cur = pid;
    for _ in 0..MAX_PARENT_STEPS {
        cur = procs.parent(cur)?;
        if seen.contains(&cur) {
            return None;
        }
        seen.push(cur);
        if let Some(found) = find(windows, |w| w.pid == Some(cur)) {
            return Some(found);
        }
    }
    None
}

/// The first window matching `hit`, as (id, focused).
fn find(windows: &[OsWindow], hit: impl Fn(&Window) -> bool) -> Option<(u64, bool)> {
    windows.iter().find_map(|os| {
        os.tabs.iter().find_map(|tab| {
            let w = tab.windows.iter().find(|w| hit(w))?;
            Some((w.id, os.is_focused && tab.is_focused && w.is_focused))
        })
    })
}
