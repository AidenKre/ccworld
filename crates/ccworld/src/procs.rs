//! Whether a process is alive, guarded by its start time against a reused pid.
//!
//! Must not know: Claude Code's file formats.

use crate::sys;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

/// How far a process's start may be from the session file's `startedAt` before the pid is
/// taken to belong to another process.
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
/// start (seconds) is known, within [`START_SLACK_S`] of it.
#[must_use]
pub fn alive(wanted: &[(u32, Option<u64>)], starts: &BTreeMap<u32, u64>) -> BTreeSet<u32> {
    wanted
        .iter()
        .filter(|(pid, started)| {
            starts
                .get(pid)
                .is_some_and(|s| started.is_none_or(|t| s.abs_diff(t) <= START_SLACK_S))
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

/// [`probe_starts`] asking `ps` once about all of `pids`.
fn probe_ps(ps: &Path, pids: &[u32], now_s: u64) -> Option<BTreeMap<u32, u64>> {
    let list: Vec<String> = pids.iter().map(u32::to_string).collect();
    let list = list.join(",");
    // The exit status is not read: measured on macOS, `ps` exits 0 while any pid exists and
    // 1, printing nothing, when none does, and that empty answer means none is alive.
    let args = ["-o", "pid=,etime=", "-p", &list];
    sys::run_with_deadline(&ps.to_string_lossy(), &args, None, PS_DEADLINE)
        .ok()
        .map(|out| parse_ps_starts(&String::from_utf8_lossy(&out.stdout), now_s))
}

#[cfg(test)]
mod tests;
