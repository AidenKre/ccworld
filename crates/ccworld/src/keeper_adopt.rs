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

/// The most bytes the file may have: an id is a few dozen. A longer file is not one the owner's
/// script wrote for this, and names nothing.
const MAX_FILE: u64 = 4096;

/// The session id on the first line of `file`; `None` when the file is missing, unreadable,
/// longer than 4096 bytes, not UTF-8, blank, or its first line is not something that may
/// name a session. Read afresh at every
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

/// The probe of the system's processes could not run, so nothing is known of any pid.
#[derive(Debug, PartialEq, Eq)]
pub struct ProbeFailed;

/// The pid of the session `file` names if its process is alive, asked of the system now:
/// among `files`, by [`alive`] and [`probe_starts`] as the lighthouse does. `Err` when the
/// file names a session and the probe could not run, which is not the same as no process.
pub fn running(
    file: &Path,
    files: &[SessionFile],
    now_s: u64,
    proc_exists: bool,
    ps: Option<&Path>,
) -> Result<Option<u32>, ProbeFailed> {
    let Some(id) = session_id(file) else {
        return Ok(None);
    };
    let named: Vec<&SessionFile> = files.iter().filter(|f| f.session_id == id).collect();
    let pids: Vec<u32> = named.iter().map(|f| f.pid).collect();
    let starts = probe_starts(&pids, now_s, proc_exists, ps).ok_or(ProbeFailed)?;
    let wanted: Vec<(u32, Option<u64>)> = named
        .iter()
        .map(|f| (f.pid, f.started_at_ms.map(|ms| ms / 1000)))
        .collect();
    let live: BTreeSet<u32> = alive(&wanted, &starts);
    Ok(named.iter().rfind(|f| live.contains(&f.pid)).map(|f| f.pid))
}

#[cfg(test)]
mod tests;
