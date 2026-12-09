//! A keeper that was started outside ccworld, named by a file holding its session id
//! (docs/decisions/0060): reading that file, and finding which live session it names.
//!
//! Must not know: how the keeper is drawn or opened, where the session directory is, or the
//! terminal. Nothing here is written.

use std::collections::BTreeSet;
use std::path::Path;

use crate::claude::sessions::SessionFile;
use crate::events::valid_session_id;
use crate::procs::{alive, probe_starts};
use crate::sys::read_capped;

/// The most bytes read of the file: an id is a few dozen, and the rest is not looked at.
const MAX_FILE: u64 = 4096;

/// The session id on the first line of `file`; `None` when the file is missing, unreadable,
/// blank, or its first line is not something that may name a session. Read afresh at every
/// call: the owner's script may rewrite it at any time.
#[must_use]
pub fn session_id(file: &Path) -> Option<String> {
    let text = read_capped(file, MAX_FILE).ok()??;
    let id = text.lines().next()?.trim();
    valid_session_id(id).then(|| id.to_string())
}

/// The pid of the live session among `live` whose id is `id`. When the same id is in several
/// files the last wins, as it does in the fleet.
#[must_use]
pub fn pid_of(id: &str, live: &[SessionFile]) -> Option<u32> {
    live.iter().rfind(|f| f.session_id == id).map(|f| f.pid)
}

/// The pid of the session `file` names if its process is alive, asked of the system now:
/// among `files`, by [`alive`] and [`probe_starts`] as the lighthouse does.
#[must_use]
pub fn running(
    file: &Path,
    files: &[SessionFile],
    now_s: u64,
    proc_exists: bool,
    ps: Option<&Path>,
) -> Option<u32> {
    let id = session_id(file)?;
    let named: Vec<&SessionFile> = files.iter().filter(|f| f.session_id == id).collect();
    let pids: Vec<u32> = named.iter().map(|f| f.pid).collect();
    let starts = probe_starts(&pids, now_s, proc_exists, ps)?;
    let wanted: Vec<(u32, Option<u64>)> = named
        .iter()
        .map(|f| (f.pid, f.started_at_ms.map(|ms| ms / 1000)))
        .collect();
    let live: BTreeSet<u32> = alive(&wanted, &starts);
    named.iter().rfind(|f| live.contains(&f.pid)).map(|f| f.pid)
}

#[cfg(test)]
mod tests;
