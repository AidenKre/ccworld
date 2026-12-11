//! What the live bench's own process uses while it runs: its share of a core, its resident
//! memory and its memory footprint (docs/decisions/0108).
//!
//! The footprint is what Activity Monitor's "Memory" column shows: on macOS the
//! `phys_footprint` that `/usr/bin/footprint` reports, on Linux the anonymous memory that is
//! resident or swapped out (`RssAnon` + `VmSwap` of `/proc/self/status`), which leaves out
//! clean file pages as the macOS figure does.
//!
//! Must not know: what the process is doing, or what is judged.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::stats;
use crate::profile::Reader;
use crate::sys;

/// Longest wait for one footprint reading.
const DEADLINE: Duration = Duration::from_secs(2);
/// Most bytes read from `/proc/self/status`.
const MAX_STATUS: u64 = 64 * 1024;

/// Where the footprint is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Footprint {
    /// The `footprint` program at this path.
    Tool(PathBuf),
    /// The status file at this path.
    Status(PathBuf),
}

impl Footprint {
    /// The source for this machine: `/proc` when `proc_exists`, else `tool` when one was found.
    pub fn system(proc_exists: bool, tool: Option<PathBuf>) -> Option<Footprint> {
        if proc_exists {
            Some(Footprint::Status(PathBuf::from("/proc/self/status")))
        } else {
            tool.map(Footprint::Tool)
        }
    }

    /// Whether a reading starts a process.
    pub fn spawns(&self) -> bool {
        matches!(self, Footprint::Tool(_))
    }

    /// This process's footprint now, in bytes; `None` when the source cannot say.
    pub fn read(&self) -> Option<u64> {
        match self {
            Footprint::Tool(program) => run_tool(program),
            Footprint::Status(path) => parse_status(&sys::read_capped(path, MAX_STATUS).ok()??),
        }
    }
}

/// Asks the `footprint` at `program` about this process.
fn run_tool(program: &Path) -> Option<u64> {
    let pid = std::process::id().to_string();
    let args = ["-f", "bytes", "--noCategories", "-p", &pid];
    let out = sys::run_with_deadline(&program.to_string_lossy(), &args, None, DEADLINE).ok()?;
    parse_tool(&String::from_utf8_lossy(&out.stdout))
}

/// The bytes of the `phys_footprint: N B` line of `footprint -f bytes`.
fn parse_tool(out: &str) -> Option<u64> {
    out.lines()
        .find_map(|line| line.trim().strip_prefix("phys_footprint:"))?
        .trim()
        .strip_suffix(" B")?
        .parse()
        .ok()
}

/// `RssAnon` plus `VmSwap` of the text of `/proc/<pid>/status`, which are in kB, in bytes.
fn parse_status(status: &str) -> Option<u64> {
    let kb = |name: &str| {
        let value = status.lines().find_map(|line| line.strip_prefix(name))?;
        value.trim().strip_suffix("kB")?.trim().parse::<u64>().ok()
    };
    (kb("RssAnon:")? + kb("VmSwap:")?).checked_mul(1024)
}

/// The share of one core used between two readings of CPU time `wall_us` apart, in
/// hundredths of a percent, rounded up. `children_us`, used by processes it started, which
/// its own CPU time leaves out, is added.
fn share_x100(before_us: u64, after_us: u64, children_us: u64, wall_us: u64) -> u64 {
    let used = after_us.saturating_sub(before_us) + children_us;
    (used * 10_000).div_ceil(wall_us.max(1))
}

/// The footprint over a run, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// Mean of the samples.
    pub mean: u64,
    /// Middle sample; the mean of the middle two of an even number.
    pub median: u64,
    /// 99th percentile, nearest rank: the largest of fewer than 100 samples.
    pub p99: u64,
    /// How many samples there were.
    pub samples: u64,
}

/// The footprint figures of `samples`, which it sorts; `None` of none.
fn held(samples: &mut [u64]) -> Option<Held> {
    let all = stats(samples);
    let n = samples.len();
    let upper = *samples.get(n / 2)?;
    let lower = samples[(n - 1) / 2];
    Some(Held {
        mean: all.mean,
        median: u64::midpoint(lower, upper),
        p99: all.p99,
        samples: n as u64,
    })
}

/// What a run used; a figure whose source could not say is `None`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Used {
    /// Share of one core, in hundredths of a percent.
    pub cpu_x100: Option<u64>,
    /// Resident memory at the end, in bytes.
    pub rss_end: Option<u64>,
    /// The largest resident memory read, in bytes.
    pub rss_max: Option<u64>,
    /// The footprint over the run.
    pub footprint: Option<Held>,
}

/// Reads the process while it runs.
#[derive(Debug)]
pub struct Gauge {
    /// Where CPU time and resident memory come from.
    reader: Option<Reader>,
    /// Where the footprint comes from.
    footprint: Option<Footprint>,
    /// CPU time when the gauge was made.
    cpu_from: Option<u64>,
    /// Largest resident memory read.
    rss_max: Option<u64>,
    /// Footprint samples.
    samples: Vec<u64>,
    /// Largest footprint read at the start of the run.
    start: Option<u64>,
}

impl Gauge {
    /// A gauge that starts counting CPU time now.
    pub fn start(reader: Option<Reader>, footprint: Option<Footprint>) -> Gauge {
        let first = reader.as_ref().and_then(Reader::read);
        Gauge {
            reader,
            footprint,
            cpu_from: first.map(|r| r.cpu_us),
            rss_max: first.map(|r| r.rss),
            samples: Vec::new(),
            start: None,
        }
    }

    /// Reads the footprint at the start of the run, as often as wanted: the largest of these
    /// readings counts as one sample, so a peak while starting is not missed and the many
    /// readings do not outweigh the rest of the run.
    pub fn sample_start(&mut self) {
        self.start = self
            .start
            .max(self.footprint.as_ref().and_then(Footprint::read));
    }

    /// Takes the sample of second `second` of the run: the footprint every time, resident
    /// memory as often as its reader asks.
    pub fn sample(&mut self, second: u64) {
        self.samples
            .extend(self.footprint.as_ref().and_then(Footprint::read));
        if let Some(reader) = &self.reader
            && second.is_multiple_of(reader.every_s())
        {
            self.rss_max = self.rss_max.max(reader.read().map(|r| r.rss));
        }
    }

    /// Takes the last sample and says what the run of `wall_us` used, counting `children_us`
    /// of CPU time of processes it started.
    pub fn finish(mut self, wall_us: u64, children_us: u64) -> Used {
        let end = self.reader.as_ref().and_then(Reader::read);
        self.samples
            .extend(self.footprint.as_ref().and_then(Footprint::read));
        self.samples.extend(self.start);
        let cpu = self
            .cpu_from
            .zip(end)
            .map(|(from, end)| share_x100(from, end.cpu_us, children_us, wall_us));
        Used {
            cpu_x100: cpu,
            rss_end: end.map(|r| r.rss),
            rss_max: self.rss_max.max(end.map(|r| r.rss)),
            footprint: held(&mut self.samples),
        }
    }
}

#[cfg(test)]
mod tests;
