//! The worker's parts on the real machine: the main socket and why there is none, the process
//! table, and whether a kitty still runs.
//!
//! Must not know: the app's types.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use super::{FOCUS_DEADLINE, RESTART, SWITCH_DEADLINE, WorkerParts};
use crate::host::{Host, NO_SWITCHING};
use crate::kitty::Incoming;
use crate::locate::SystemProcesses;
use crate::rc::{self, Remote, find_socket};
use crate::tty::{find_program, run_with_deadline};

/// How long `ps -p` may take to say whether a kitty is alive.
const ALIVE_DEADLINE: Duration = Duration::from_secs(1);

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
        if !Host::of(env).kitty && !has("KITTY_LISTEN_ON") && !has("CCWORLD_KITTY_SOCKET") {
            NO_SWITCHING.to_string()
        } else if has("KITTY_WINDOW_ID") && !has("KITTY_LISTEN_ON") && !has("CCWORLD_KITTY_SOCKET")
        {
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
