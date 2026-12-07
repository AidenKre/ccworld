//! Since when ccworld has been running: a record in its state directory, which bounds the life
//! of a saved approval (docs/decisions/0028). A record counts only while the process it names
//! is alive.
//!
//! Must not know: how the process table is read, or how the keeper is started.

use super::rules::{Cleanup, expire, rule_file};
use crate::procs::alive;
use crate::sys::{read_capped, write_atomic};
use ccworld_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The record's name in the state directory.
const RECORD: &str = "keeper-run.json";

/// The most bytes read of a record, which holds three numbers.
const MAX_RECORD: u64 = 4096;

/// Start times in seconds since the epoch of those of the pids that exist, given the time now
/// in seconds; `None` if it cannot be found out. [`crate::procs::probe_starts`] is one.
pub type Starts<'a> = &'a dyn Fn(&[u32], u64) -> Option<BTreeMap<u32, u64>>;

/// A process told apart from a later one with the same pid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Process {
    /// The process id.
    pub pid: u32,
    /// When it started, in seconds since the epoch.
    pub start_s: u64,
}

/// The ccworld whose run saved approvals belong to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunRecord {
    /// The process that wrote the record.
    pub owner: Process,
    /// When it was written, in milliseconds since the epoch: an approval saved in a file not
    /// modified since is from before this run.
    pub written_ms: u64,
}

/// What [`expire`] did with the rule file of one keeper directory.
#[derive(Debug)]
pub struct Expiry {
    /// The rule file.
    pub file: PathBuf,
    /// What was done, or why nothing could be.
    pub result: io::Result<Cleanup>,
}

/// What [`prepare`] found and did.
#[derive(Debug)]
pub struct Prepared {
    /// The live record; `None` if there is none and none could be written, in which case no
    /// saved approval may be honoured.
    pub record: Option<RunRecord>,
    /// One result per directory given.
    pub rules: Vec<Expiry>,
}

/// The process `pid` with its start time; `None` if `probe` cannot tell it.
pub fn this_process(pid: u32, now_ms: u64, probe: Starts) -> Option<Process> {
    let start_s = *probe(&[pid], now_ms / 1000)?.get(&pid)?;
    Some(Process { pid, start_s })
}

/// The record in `state_dir` if its process is alive: the pid exists and started when the
/// record says, so a reused pid does not count. A missing or damaged record, or a failed
/// probe, is `None`.
pub fn live_record(state_dir: &Path, now_ms: u64, probe: Starts) -> Option<RunRecord> {
    let record = read_record(state_dir)?;
    let found = probe(&[record.owner.pid], now_ms / 1000)?;
    is_one_of(record.owner, &found).then_some(record)
}

/// For ccworld's start and for just before the keeper is launched: leaves a live record as it
/// is, so a second window does not reset approvals, else writes one for `me`; then takes the
/// approval out of the rule file of each of `directories` unless the file was modified since
/// the record was written. With no record, it is taken out whatever the file's age.
pub fn prepare(
    state_dir: &Path,
    me: Option<Process>,
    directories: &[PathBuf],
    now_ms: u64,
    probe: Starts,
) -> Prepared {
    let record = live_record(state_dir, now_ms, probe).or_else(|| {
        let record = RunRecord {
            owner: me?,
            written_ms: now_ms,
        };
        write_record(state_dir, record).ok()?;
        Some(record)
    });
    let rules = expire_all(directories, record.map(|r| r.written_ms));
    Prepared { record, rules }
}

/// For ccworld's exit: if `me` owns the record, removes it and takes the approval out of the
/// rule file of each of `directories`, however new. Otherwise does nothing and returns empty.
pub fn quit(state_dir: &Path, me: Process, directories: &[PathBuf]) -> Vec<Expiry> {
    let mine = BTreeMap::from([(me.pid, me.start_s)]);
    if !read_record(state_dir).is_some_and(|record| is_one_of(record.owner, &mine)) {
        return Vec::new();
    }
    // Removed first, so nothing is honoured while the rule files are rewritten. A record that
    // stays behind names a process that is about to end, so it stops counting by itself.
    fs::remove_file(state_dir.join(RECORD)).ok();
    expire_all(directories, None)
}

/// Whether `starts` holds `process`, by [`alive`]'s rule.
fn is_one_of(process: Process, starts: &BTreeMap<u32, u64>) -> bool {
    !alive(&[(process.pid, Some(process.start_s))], starts).is_empty()
}

fn expire_all(directories: &[PathBuf], written_ms: Option<u64>) -> Vec<Expiry> {
    directories
        .iter()
        .map(|directory| {
            let file = rule_file(directory);
            let result = expire(&file, written_ms);
            Expiry { file, result }
        })
        .collect()
}

fn read_record(state_dir: &Path) -> Option<RunRecord> {
    let text = read_capped(&state_dir.join(RECORD), MAX_RECORD).ok()??;
    let value = ccworld_json::parse(&text).ok()?;
    let number = |key| value.get(key).and_then(Value::as_u64);
    Some(RunRecord {
        owner: Process {
            pid: u32::try_from(number("pid")?).ok()?,
            start_s: number("start_s")?,
        },
        written_ms: number("written_ms")?,
    })
}

fn write_record(state_dir: &Path, record: RunRecord) -> io::Result<()> {
    let members = [
        ("pid", u64::from(record.owner.pid)),
        ("start_s", record.owner.start_s),
        ("written_ms", record.written_ms),
    ];
    let value = Value::Object(
        members
            .into_iter()
            .map(|(key, number)| (key.to_string(), number.into()))
            .collect(),
    );
    let mut text = value.to_compact();
    text.push('\n');
    write_atomic(&state_dir.join(RECORD), text.as_bytes(), 0o600)
}

#[cfg(test)]
mod tests;
