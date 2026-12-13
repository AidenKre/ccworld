//! Which processes run: the fleet's probes of them, and the record that this ccworld is one.
//!
//! Must not know: the terminal, or what a command prints.

use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};

use super::{Ctx, program};
use crate::app::sources::{Ask, Probe};
use crate::claude::settings_gen::run_record::prepare;
use crate::procs::{ask_starts, probe_starts};

/// Records that this ccworld is running, which approvals the keeper saved depend on. On its
/// own thread, because finding the start time asks `ps` and the first frame must not wait.
///
/// A saved approval is removed from the rule file of `directory`, the keeper's if that exists,
/// and so again when ccworld quits. A directory chosen later is cleared when the keeper is
/// launched.
pub(super) fn mark_running(
    state_dir: &Path,
    directory: Option<PathBuf>,
    proc_exists: bool,
    ps: Option<PathBuf>,
    now_ms: u64,
) -> JoinHandle<()> {
    let state_dir = state_dir.to_path_buf();
    thread::spawn(move || {
        let probe = |pids: &[u32], now_s| probe_starts(pids, now_s, proc_exists, ps.as_deref());
        let directories: Vec<PathBuf> = directory.into_iter().collect();
        let pid = std::process::id();
        prepare(&state_dir, pid, &directories, now_ms, &probe);
    })
}

/// Asks `/proc`, or else the `ps` on the environment's PATH, which processes exist.
pub(super) fn liveness(ctx: &Ctx) -> Probe {
    let (proc_exists, ps) = (ctx.proc_exists, program(&ctx.env, "ps"));
    Box::new(move |pids, now_s| probe_starts(pids, now_s, proc_exists, ps.as_deref()))
}

/// How the fleet's periodic probes are started without a tick waiting for `ps`; `None` where
/// `/proc` answers at once.
pub(super) fn liveness_aside(proc_exists: bool, ps: Option<PathBuf>) -> Option<Ask> {
    (!proc_exists).then(|| -> Ask {
        Box::new(move |pids, now_s| {
            let mut asking = ask_starts(pids, now_s, ps.as_deref());
            Box::new(move || asking.answer())
        })
    })
}
