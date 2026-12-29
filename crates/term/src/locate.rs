//! Finds the kitty window that holds a pid, whether that window has focus, and whether its
//! tab is out of sight.
//!
//! The method, cheapest first: `KITTY_WINDOW_ID` from the process's own environment; a
//! window whose root or foreground processes include the pid; the window whose shell is an
//! ancestor of the pid. A process's initial environment never changes, so a caller reads it
//! once per pid (`kitty_env`) and keeps the answer while the pid's start time
//! (`ProcessInfo::started`) stays the same, which tells a reused pid apart. The ancestor walk
//! spawns a process per step and belongs to an explicit switch only, never to the focus
//! check. A session inside tmux or screen is not found.
//!
//! Must not know: the app's types, how answers are cached, or the socket protocol.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::ls::{OsWindow, Window};
use crate::rc::trusted_socket;
use crate::tty::run_with_deadline;

#[cfg(test)]
mod system_tests;
#[cfg(test)]
mod tests;

/// How long reading one environment may take, and how long the whole ancestor walk may
/// take: `ps` answers in milliseconds, and a hung one must not stall a switch for long.
const DEADLINE: Duration = Duration::from_secs(1);

/// The largest `/proc` file read, as `run_with_deadline` caps `ps` output. The kernel
/// allows an environment of several MiB; a larger one is treated as unreadable.
const MAX_PROC_FILE: u64 = 1 << 20;

/// The size of `sun_path`. A socket path must be shorter, leaving room for the NUL.
#[cfg(target_os = "linux")]
const SUN_PATH: usize = 108;
/// The size of `sun_path`. A socket path must be shorter, leaving room for the NUL.
#[cfg(not(target_os = "linux"))]
const SUN_PATH: usize = 104;

/// The most parent steps the ancestor walk takes. A shell under a few wrappers is far closer;
/// the cap bounds the spawns when the pid is not in kitty at all.
pub const MAX_PARENT_STEPS: usize = 32;

/// What locating a window needs to know about other processes.
pub trait ProcessInfo: Send {
    /// The environment `pid` started with, as raw text: NUL-terminated `NAME=value` entries
    /// (Linux `/proc`), or `ps -E` output, the arguments followed by ` NAME=value` words
    /// (macOS). `None` when it cannot be read.
    fn environ(&self, pid: u32) -> Option<String>;

    /// The parent of `pid`, or `None` when it cannot be read by `end`.
    fn parent(&self, pid: u32, end: Instant) -> Option<u32>;

    /// When each of `pids` started, as text that differs between two processes that held the
    /// same pid one after the other (to the second on macOS). A pid that cannot be read by
    /// `end` is left out. The default knows none, so a caller cannot tell a reused pid apart.
    fn started(&self, _pids: &[u32], _end: Instant) -> HashMap<u32, String> {
        HashMap::new()
    }

    /// The terminal `pid` runs on, such as `ttys004` or `pts/3`; `None` when it has none or it
    /// cannot be read, which is what the default says.
    fn tty(&self, _pid: u32) -> Option<String> {
        None
    }
}

/// The machine's own process table: `/proc` where the system has it, else `ps`. Reads only
/// what any process of the same user may read.
#[derive(Debug)]
pub struct SystemProcesses {
    /// The `/proc` directory to read, or `None` to run `ps`.
    proc_root: Option<PathBuf>,
    /// The `ps` program and any arguments that go before the ones given; empty when there
    /// is no `ps`, and then every question it would answer has no answer.
    ps: Vec<String>,
}

impl SystemProcesses {
    /// Reads `/proc` when `proc_exists`, else runs `ps`, the absolute path
    /// [`find_program`](crate::tty::find_program) gave, if any.
    pub fn new(proc_exists: bool, ps: Option<&Path>) -> SystemProcesses {
        SystemProcesses {
            proc_root: proc_exists.then(|| PathBuf::from("/proc")),
            ps: ps
                .map(|p| p.to_string_lossy().into_owned())
                .into_iter()
                .collect(),
        }
    }

    fn ps(&self, args: &[&str], deadline: Duration) -> Option<String> {
        let (program, first) = self.ps.split_first()?;
        let all: Vec<&str> = first
            .iter()
            .map(String::as_str)
            .chain(args.iter().copied())
            .collect();
        run_with_deadline(program, &all, false, deadline).ok()
    }
}

impl ProcessInfo for SystemProcesses {
    fn environ(&self, pid: u32) -> Option<String> {
        match &self.proc_root {
            Some(root) => read_proc(root, pid, "environ"),
            None => self.ps(
                &["-E", "-ww", "-o", "command=", "-p", &pid.to_string()],
                DEADLINE,
            ),
        }
    }

    fn parent(&self, pid: u32, end: Instant) -> Option<u32> {
        if let Some(root) = &self.proc_root {
            return parse_proc_stat_ppid(&read_proc(root, pid, "stat")?);
        }
        let left = end.saturating_duration_since(Instant::now());
        parse_ppid(&self.ps(&["-o", "ppid=", "-p", &pid.to_string()], left)?)
    }

    fn tty(&self, pid: u32) -> Option<String> {
        if let Some(root) = &self.proc_root {
            let input = fs::read_link(root.join(pid.to_string()).join("fd/0")).ok()?;
            return tty_name(input.to_str()?.strip_prefix("/dev/")?);
        }
        tty_name(&self.ps(&["-o", "tty=", "-p", &pid.to_string()], DEADLINE)?)
    }

    /// One `/proc/<pid>/stat` read per pid, or one `ps` call for all of them.
    fn started(&self, pids: &[u32], end: Instant) -> HashMap<u32, String> {
        if let Some(root) = &self.proc_root {
            let read = |pid: u32| parse_proc_stat_start(&read_proc(root, pid, "stat")?);
            return pids.iter().filter_map(|&p| Some((p, read(p)?))).collect();
        }
        if pids.is_empty() {
            return HashMap::new();
        }
        let list: Vec<String> = pids.iter().map(u32::to_string).collect();
        let left = end.saturating_duration_since(Instant::now());
        self.ps(&["-o", "pid=,lstart=", "-p", &list.join(",")], left)
            .map_or_else(HashMap::new, |out| parse_ps_started(&out))
    }
}

/// `text` as a terminal's name: a serial line or pseudo-terminal, not the `??` of a process
/// without one, nor `null` or a pipe.
fn tty_name(text: &str) -> Option<String> {
    let name = text.trim();
    (name.starts_with("tty") || name.starts_with("pts/")).then(|| name.to_string())
}

/// `<root>/<pid>/<file>` as text if at most `MAX_PROC_FILE` bytes; the values looked for
/// are ASCII, so lossy is enough.
fn read_proc(root: &Path, pid: u32, file: &str) -> Option<String> {
    let f = File::open(root.join(pid.to_string()).join(file)).ok()?;
    let mut bytes = Vec::new();
    // One byte past the cap tells exactly the cap from more.
    f.take(MAX_PROC_FILE + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= MAX_PROC_FILE).then(|| String::from_utf8_lossy(&bytes).into_owned())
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

/// The start time from `/proc/<pid>/stat`, in clock ticks since boot: field 22, the twentieth
/// after the command name.
fn parse_proc_stat_start(stat: &str) -> Option<String> {
    let (_, rest) = stat.rsplit_once(')')?;
    rest.split_whitespace().nth(19).map(str::to_string)
}

/// Each pid's start time from `ps -o pid=,lstart=` output, one `<pid> <date>` line each; the
/// date is kept as text, since it is only compared.
fn parse_ps_started(out: &str) -> HashMap<u32, String> {
    out.lines()
        .filter_map(|line| {
            let (pid, date) = line.trim().split_once(char::is_whitespace)?;
            Some((pid.parse().ok()?, date.trim().to_string()))
        })
        .collect()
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
/// Each candidate must be absolute (a relative one would resolve against ccworld's own
/// directory), shorter than `sun_path` (no connect could reach it) and pass `trusted_socket`
/// for `own_uid`; an abstract `unix:@name`, `fd:` or `tcp:` address is never used.
pub fn instance_socket(env: &KittyEnv, tmpdir: &Path, own_uid: u32) -> Option<PathBuf> {
    let listen = env
        .listen_on
        .as_deref()
        .and_then(|a| a.strip_prefix("unix:"))
        .map(PathBuf::from);
    let by_pid = env.kitty_pid.map(|pid| tmpdir.join(format!("kitty-{pid}")));
    listen
        .into_iter()
        .chain(by_pid)
        .find(|p| p.is_absolute() && p.as_os_str().len() < SUN_PATH && trusted_socket(p, own_uid))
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
/// whose root pid is reached within `MAX_PARENT_STEPS` parent steps, stopping at a repeat,
/// all steps together within one deadline of one second. `None` when every step fails.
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

/// Whether the window whose root or foreground processes include `pid` sits in a tab behind
/// another tab that is showing in the same OS window. False when no window holds `pid`, or no
/// tab there is said to be showing. The pid, not `KITTY_WINDOW_ID`, finds the window: under
/// tmux or in a terminal started from kitty that variable names a window `pid` is not in.
pub fn tab_hidden(pid: u32, windows: &[OsWindow]) -> bool {
    let holds = |w: &Window| w.pid == Some(pid) || w.foreground_pids.contains(&pid);
    windows.iter().any(|os| {
        let mine = os.tabs.iter().find(|t| t.windows.iter().any(holds));
        mine.is_some_and(|t| !t.is_active) && os.tabs.iter().any(|t| t.is_active)
    })
}

/// The window whose root pid is an ancestor of `pid`, as (id, focused).
fn walk_up(pid: u32, windows: &[OsWindow], procs: &dyn ProcessInfo) -> Option<(u64, bool)> {
    let end = Instant::now().checked_add(DEADLINE)?;
    let mut seen = vec![pid];
    let mut cur = pid;
    for _ in 0..MAX_PARENT_STEPS {
        cur = procs.parent(cur, end)?;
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
