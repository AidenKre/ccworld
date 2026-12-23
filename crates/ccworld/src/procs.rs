//! Whether a process is alive, guarded by its start time against a reused pid.
//!
//! Must not know: Claude Code's file formats.

use crate::sys;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

/// How long after the session file's `startedAt` a process may start before the pid is taken
/// to belong to another process. A process that started before `startedAt` is always kept,
/// however long before: a session waiting at the trust-folder prompt writes its file only once
/// the folder is trusted, so its process predates the file by the whole wait, and a reused pid
/// always belongs to a process that started after the file was written.
pub const START_SLACK_S: u64 = 10;

/// Kernel clock ticks per second in `/proc/<pid>/stat`.
const CLK_TCK: u64 = 100;

/// Most bytes read from `/proc/stat`, which holds a line per CPU.
const MAX_PROC_STAT: u64 = 1 << 20;

/// Most bytes read from `/proc/<pid>/stat`.
const MAX_PID_STAT: u64 = 4096;

/// Longest wait for the one `ps` call.
const PS_DEADLINE: Duration = Duration::from_secs(1);

/// Parses `ps` elapsed time, `[[dd-]hh:]mm:ss` or plain seconds, into seconds.
#[must_use]
pub fn parse_etime(s: &str) -> Option<u64> {
    fn num(s: &str) -> Option<u64> {
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse().ok()
    }
    let (days, clock) = match s.split_once('-') {
        Some((d, rest)) => (Some(num(d)?), rest),
        None => (None, s),
    };
    let parts: Vec<&str> = clock.split(':').collect();
    // A day count only comes with a full hh:mm:ss.
    let shape_ok = if days.is_some() {
        parts.len() == 3
    } else {
        parts.len() <= 3
    };
    if !shape_ok {
        return None;
    }
    let mut secs = 0u64;
    for p in &parts {
        secs = secs.checked_mul(60)?.checked_add(num(p)?)?;
    }
    secs.checked_add(days.unwrap_or(0).checked_mul(86_400)?)
}

/// Parses `pid etime` lines (`ps -o pid=,etime=`) into each pid's start time in seconds
/// since the epoch, given the current time. Lines that do not parse are skipped.
#[must_use]
pub fn parse_ps_starts(out: &str, now_s: u64) -> BTreeMap<u32, u64> {
    out.lines()
        .filter_map(|line| {
            let mut f = line.split_whitespace();
            let (pid, etime) = (f.next()?, f.next()?);
            if f.next().is_some() {
                return None;
            }
            Some((pid.parse().ok()?, now_s.saturating_sub(parse_etime(etime)?)))
        })
        .collect()
}

/// Reads a process's start time in seconds since the epoch from the text of
/// `/proc/<pid>/stat`, given the boot time.
///
/// The command name in field 2 may hold spaces and parentheses, so fields are counted from
/// after the last `)`; field 22 is the start in clock ticks since boot.
#[must_use]
pub fn parse_proc_start(stat: &str, btime_s: u64) -> Option<u64> {
    let after = stat.get(stat.rfind(')')? + 1..)?;
    // `after` begins at field 3, so field 22 is the 20th.
    let ticks: u64 = after.split_whitespace().nth(19)?.parse().ok()?;
    btime_s.checked_add(ticks / CLK_TCK)
}

/// Reads the boot time in seconds since the epoch from the text of `/proc/stat`.
#[must_use]
pub fn parse_btime(proc_stat: &str) -> Option<u64> {
    proc_stat
        .lines()
        .find_map(|l| l.strip_prefix("btime "))?
        .trim()
        .parse()
        .ok()
}

/// The pids among `wanted` that are alive: present in `starts` and, when the session file's
/// start (seconds) is known, not started more than [`START_SLACK_S`] after it. A process
/// started any time before that start is kept, since a session's file is written after its
/// process began, however long after.
#[must_use]
pub fn alive(wanted: &[(u32, Option<u64>)], starts: &BTreeMap<u32, u64>) -> BTreeSet<u32> {
    wanted
        .iter()
        .filter(|(pid, started)| {
            starts
                .get(pid)
                .is_some_and(|s| started.is_none_or(|t| *s <= t.saturating_add(START_SLACK_S)))
        })
        .map(|(pid, _)| *pid)
        .collect()
}

/// Start times of those of `pids` that exist: from `/proc` when `proc_exists`, else from one
/// call of `ps`, the absolute path found at start. `None` when the probe could not run (no
/// `/proc/stat`, no `ps`, or `ps` failed to start or timed out): that says nothing about any
/// pid, unlike an empty map, which says none exists.
#[must_use]
pub fn probe_starts(
    pids: &[u32],
    now_s: u64,
    proc_exists: bool,
    ps: Option<&Path>,
) -> Option<BTreeMap<u32, u64>> {
    if pids.is_empty() {
        Some(BTreeMap::new())
    } else if proc_exists {
        probe_proc(Path::new("/proc"), pids)
    } else {
        probe_ps(ps?, pids, now_s)
    }
}

/// [`probe_starts`] reading a `/proc`-shaped tree at `root`.
fn probe_proc(root: &Path, pids: &[u32]) -> Option<BTreeMap<u32, u64>> {
    let btime = sys::read_capped(&root.join("stat"), MAX_PROC_STAT)
        .ok()
        .flatten()
        .and_then(|t| parse_btime(&t))?;
    Some(
        pids.iter()
            .filter_map(|&pid| {
                let path = root.join(pid.to_string()).join("stat");
                let text = sys::read_capped(&path, MAX_PID_STAT).ok()??;
                Some((pid, parse_proc_start(&text, btime)?))
            })
            .collect(),
    )
}

/// The arguments that ask `ps` once about all of `pids`.
fn ps_args(list: &str) -> [&str; 4] {
    ["-o", "pid=,etime=", "-p", list]
}

/// `pids` as `ps -p` takes them.
fn pid_list(pids: &[u32]) -> String {
    let list: Vec<String> = pids.iter().map(u32::to_string).collect();
    list.join(",")
}

/// [`probe_starts`] asking `ps` once about all of `pids`.
fn probe_ps(ps: &Path, pids: &[u32], now_s: u64) -> Option<BTreeMap<u32, u64>> {
    let list = pid_list(pids);
    // The exit status is not read: measured on macOS, `ps` exits 0 while any pid exists and
    // 1, printing nothing, when none does, and that empty answer means none is alive.
    sys::run_with_deadline(&ps.to_string_lossy(), &ps_args(&list), None, PS_DEADLINE)
        .ok()
        .map(|out| parse_ps_starts(&String::from_utf8_lossy(&out.stdout), now_s))
}

/// A [`probe_starts`] by `ps` that was started and has not been waited for. Dropping it ends
/// the `ps`.
pub struct Asking {
    /// The `ps`; `None` when there was none to wait for.
    ps: Option<sys::Started>,
    /// The answer when there is no `ps`.
    known: Option<BTreeMap<u32, u64>>,
    /// The time the question was asked, in seconds since the epoch.
    now_s: u64,
}

/// Starts finding what [`probe_starts`] finds where there is no `/proc`, and returns at once.
#[must_use]
pub fn ask_starts(pids: &[u32], now_s: u64, ps: Option<&Path>) -> Asking {
    let started = ps.filter(|_| !pids.is_empty()).and_then(|ps| {
        let list = pid_list(pids);
        sys::start(&ps.to_string_lossy(), &ps_args(&list), None, PS_DEADLINE).ok()
    });
    Asking {
        ps: started,
        known: pids.is_empty().then(BTreeMap::new),
        now_s,
    }
}

impl Asking {
    /// `None` while `ps` still runs, then what [`probe_starts`] would have returned. Never
    /// waits.
    pub fn answer(&mut self) -> Option<Option<BTreeMap<u32, u64>>> {
        let Some(ps) = self.ps.as_mut() else {
            return Some(self.known.clone());
        };
        let out = ps.try_finish()?;
        Some(
            out.ok()
                .map(|out| parse_ps_starts(&String::from_utf8_lossy(&out.stdout), self.now_s)),
        )
    }

    /// How long the `ps` that answered ran; zero when there was none.
    pub fn ran(&self) -> Duration {
        self.ps.as_ref().map_or(Duration::ZERO, sys::Started::ran)
    }
}

#[cfg(test)]
mod tests;
