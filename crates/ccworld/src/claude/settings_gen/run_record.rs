//! Which saved approvals belong to the ccworld now running: a record in its state directory
//! of the process, since when, and the rule files it has cleared (docs/decisions/0028 and
//! 0030). A record counts only while the process it names is alive.
//!
//! Must not know: how the process table is read, or how the keeper is started.

use super::rules::{Cleanup, allowed_since, expire, rule_file};
use crate::procs::alive;
use crate::sys::{read_capped, write_atomic};
use ccworld_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The record's name in the state directory.
const RECORD: &str = "keeper-run.json";

/// The most bytes read of a record: three numbers and a path for each keeper directory.
const MAX_RECORD: u64 = 64 << 10;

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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunRecord {
    /// The process that wrote the record.
    pub owner: Process,
    /// When it was written, in milliseconds since the epoch: only an approval saved in a file
    /// modified after this is honoured.
    pub written_ms: u64,
    /// The rule files from which this run has removed the approval or found it absent. An
    /// approval in any other file is from before this run.
    pub cleared: Vec<PathBuf>,
}

/// What was done with one rule file.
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
    /// The live record as it now is on disk; `None` if that cannot be established, in which
    /// case the keeper's saved approval will not be honoured.
    pub record: Option<RunRecord>,
    /// One result per directory given.
    pub rules: Vec<Expiry>,
}

/// The record in `state_dir` if its process is alive: the pid exists and started when the
/// record says, so a reused pid does not count. A missing or damaged record, or a failed
/// probe, is `None`.
pub fn live_record(state_dir: &Path, now_ms: u64, probe: Starts) -> Option<RunRecord> {
    let record = read_record(state_dir)?;
    let found = probe(&[record.owner.pid], now_ms / 1000)?;
    is_one_of(record.owner, &found).then_some(record)
}

/// For ccworld's start and for just before the keeper is launched, by the process `pid`.
///
/// A live record keeps its owner and time, so a second window does not reset approvals;
/// otherwise one is written for `pid`. Then the approval is removed from the rule file of each
/// of `directories` that the record has not cleared, however new, and the file is added to
/// the record only if that succeeded, so a failure is tried again next time.
///
/// `probe` is asked once. If it fails, or does not know `pid` itself, an existing record is
/// left as it is.
pub fn prepare(
    state_dir: &Path,
    pid: u32,
    directories: &[PathBuf],
    now_ms: u64,
    probe: Starts,
) -> Prepared {
    let held = read_record(state_dir);
    let mut asked = vec![pid];
    asked.extend(held.as_ref().map(|record| record.owner.pid));
    let found = probe(&asked, now_ms / 1000).unwrap_or_default();
    let known = found.get(&pid).map(|&start_s| Process { pid, start_s });
    let Some(me) = known else {
        let mut cleared = held.map_or_else(Vec::new, |record| record.cleared);
        let rules = clear(directories, &mut cleared);
        return Prepared {
            record: None,
            rules,
        };
    };
    let live = held.filter(|record| is_one_of(record.owner, &found));
    let was = live.clone();
    let mut record = live.unwrap_or(RunRecord {
        owner: me,
        written_ms: now_ms,
        cleared: Vec::new(),
    });
    let rules = clear(directories, &mut record.cleared);
    let on_disk = was.as_ref() == Some(&record) || write_record(state_dir, &record).is_ok();
    Prepared {
        record: on_disk.then_some(record),
        rules,
    }
}

/// For the approval hook: whether the saved approval of a keeper started in `directory` may be
/// honoured. Yes only if the record is live, has cleared the rule file, and the file holds the
/// allow rule and was modified after the record was written. Anything unreadable is no.
pub fn approval_saved(state_dir: &Path, directory: &Path, now_ms: u64, probe: Starts) -> bool {
    let file = rule_file(directory);
    live_record(state_dir, now_ms, probe).is_some_and(|record| {
        record.cleared.contains(&file)
            && allowed_since(&file).is_some_and(|saved| saved > record.written_ms)
    })
}

/// For the exit of the process `pid`: if it owns the record, removes the record and takes the
/// approval out of every rule file it had cleared, however new, but those in `spare`, which
/// are not opened; a file is spared by its path as written or, where both exist, as the same
/// file by another spelling. Otherwise does nothing and returns empty.
pub fn quit(state_dir: &Path, pid: u32, spare: &[PathBuf]) -> Vec<Expiry> {
    let Some(record) = read_record(state_dir).filter(|record| record.owner.pid == pid) else {
        return Vec::new();
    };
    // Removed first, so nothing is honoured while the rule files are rewritten. A record that
    // stays behind names a process that is about to end, so it stops counting by itself.
    fs::remove_file(state_dir.join(RECORD)).ok();
    record
        .cleared
        .into_iter()
        .filter(|file| !is_spared(file, spare))
        .map(|file| {
            let result = expire(&file);
            Expiry { file, result }
        })
        .collect()
}

/// Whether `file` is one of `spare`, by path or as the same file on disk.
fn is_spared(file: &Path, spare: &[PathBuf]) -> bool {
    let real = fs::canonicalize(file).ok();
    spare
        .iter()
        .any(|s| s == file || real.is_some() && real == fs::canonicalize(s).ok())
}

/// Removes the approval from the rule file of each of `directories` not in `cleared`, adding
/// each file that succeeds.
fn clear(directories: &[PathBuf], cleared: &mut Vec<PathBuf>) -> Vec<Expiry> {
    directories
        .iter()
        .map(|directory| {
            let file = rule_file(directory);
            let result = if cleared.contains(&file) {
                Ok(Cleanup::Kept)
            } else {
                expire(&file)
            };
            if matches!(
                result,
                Ok(Cleanup::Absent | Cleanup::Unchanged | Cleanup::Removed)
            ) {
                cleared.push(file.clone());
            }
            Expiry { file, result }
        })
        .collect()
}

/// Whether `starts` holds `process`, by [`alive`]'s rule.
fn is_one_of(process: Process, starts: &BTreeMap<u32, u64>) -> bool {
    !alive(&[(process.pid, Some(process.start_s))], starts).is_empty()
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
        cleared: value
            .get("cleared")
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .filter_map(|file| file.as_str().map(PathBuf::from))
            .collect(),
    })
}

fn write_record(state_dir: &Path, record: &RunRecord) -> io::Result<()> {
    // A path that is not UTF-8 is left out: its approval is then never honoured.
    let cleared = record
        .cleared
        .iter()
        .filter_map(|file| file.to_str().map(Value::from))
        .collect();
    let members = [
        ("pid", u64::from(record.owner.pid).into()),
        ("start_s", record.owner.start_s.into()),
        ("written_ms", record.written_ms.into()),
        ("cleared", Value::Array(cleared)),
    ];
    let value = Value::Object(
        members
            .into_iter()
            .map(|(key, value): (&str, Value)| (key.to_string(), value))
            .collect(),
    );
    let mut text = value.to_compact();
    text.push('\n');
    write_atomic(&state_dir.join(RECORD), text.as_bytes(), 0o600)
}

#[cfg(test)]
mod tests;
