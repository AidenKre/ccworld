//! The profile report: what the stored run files add up to, set against the budgets of
//! CONSTRAINTS.md (docs/decisions/0093). It reads the run files the sampler wrote and
//! changes nothing.
//!
//! Must not know: the command line, the terminal, or how a run is sampled.

mod clear;
mod figures;
mod read;
mod render;
mod rows;
mod sizes;
mod sources;
mod totals;
mod writes;

use std::path::Path;

pub use clear::{Doomed, doomed, remove};
use figures::{Acc, Stats};
pub use render::{json, text};
pub use rows::{Row, Verdict};
use sizes::{Sizes, Tally};
use totals::{Overall, copy_means};
pub use writes::Writes;

use super::files;

/// Which stored runs a report covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Select {
    /// Every run there is.
    All,
    /// The newest this many.
    Last(u32),
    /// Runs that began within this many seconds before now.
    Since(u64),
}

/// One run that was read: its file name and the build its header names.
#[derive(Debug, PartialEq, Eq)]
pub struct RunBuild {
    /// The file's name, `run-<start time>.jsonl`.
    pub file: String,
    /// The build, or `unknown` for a run written before its header named one.
    pub build: String,
}

/// What the stored runs add up to.
#[derive(Debug, PartialEq, Eq)]
pub struct Report {
    /// Runs read, those with no samples excluded.
    pub runs: u64,
    /// Runs chosen but left out for having no samples, or not being readable.
    pub skipped: u64,
    /// Everything together. Its CPU mean and resident memory are from the runs' own totals
    /// where they have them (decision 0235).
    pub all: Stats,
    /// Runs whose figures came from their totals and not from their samples.
    pub from_totals: u64,
    /// By ships on the map: 0, 1 to 3, 4 to 8, 9 or more.
    pub buckets: [Stats; 4],
    /// Idle, then busy (at least one ship working).
    pub states: [Stats; 2],
    /// Drawn, then hidden: the time the picture was in sight, and the time ccworld's tab was
    /// out of sight, or the terminal not reading, and nothing was composed or presented
    /// (decisions 0099, 0190). Hidden time has
    /// CPU and memory but no frames.
    pub visibility: [Stats; 2],
    /// The drawn time that the drawn-only verdicts are judged on: samples that counted their
    /// hidden ticks and were mostly drawn. Unlike the drawn row of `visibility`, it leaves out
    /// samples of runs that never counted hidden ticks, which read as drawn without being known
    /// to have been.
    pub drawn: Stats,
    /// Milliseconds the samples stand for that did not count their hidden ticks (decision 0128).
    pub undated_ms: u64,
    /// The worst 99th percentile of frame time of any run, in microseconds: the percentiles
    /// of separate runs cannot be merged, but the pooled one cannot be above the highest.
    pub frame_p99_us: Option<u64>,
    /// The writes to the terminal, which are in no frame time (decision 0190).
    pub writes: Writes,
    /// The window sizes seen, and how often the size changed.
    pub sizes: Sizes,
    /// Each run read, oldest first, so a figure can be tied to the build that made it.
    pub run_builds: Vec<RunBuild>,
}

/// The names of the ship-count rows.
pub const BUCKETS: [&str; 4] = ["0 ships", "1-3 ships", "4-8 ships", "9+ ships"];
/// The names of the rows for time the picture was drawn and time it was hidden.
pub const VISIBILITY: [&str; 2] = ["drawn", "hidden (nothing composed or drawn)"];
/// The names of the idle and busy rows.
pub const STATES: [&str; 2] = ["idle", "busy (a ship working)"];

/// The ship-count row of a map with `ships` ships.
fn bucket_of(ships: u64) -> usize {
    match ships {
        0 => 0,
        1..=3 => 1,
        4..=8 => 2,
        _ => 3,
    }
}

/// The start time a run file's name carries.
fn start_of(path: &Path) -> Option<u64> {
    let name = path.file_name()?.to_str()?;
    name.strip_prefix("run-")?
        .strip_suffix(".jsonl")?
        .parse()
        .ok()
}

/// The run files `select` picks from `dir`, oldest first; `now_s` is seconds since the epoch.
fn chosen(dir: &Path, select: Select, now_s: u64) -> Vec<std::path::PathBuf> {
    let all = files::list(dir);
    match select {
        Select::All => all,
        Select::Last(n) => {
            let keep = all.len().saturating_sub(n as usize);
            all.into_iter().skip(keep).collect()
        }
        Select::Since(secs) => {
            let from = now_s.saturating_sub(secs);
            all.into_iter()
                .filter(|p| start_of(p).is_some_and(|s| s >= from))
                .collect()
        }
    }
}

/// Reads the runs `select` picks from `dir`. `None` when there are no run files to read
/// at all among those picked.
pub fn build(dir: &Path, select: Select, now_s: u64) -> Option<Report> {
    let picked = chosen(dir, select, now_s);
    if picked.is_empty() {
        return None;
    }
    let mut all = Acc::default();
    let mut buckets: [Acc; 4] = Default::default();
    let mut states: [Acc; 2] = Default::default();
    let mut visibility: [Acc; 2] = Default::default();
    let mut drawn = Acc::default();
    let mut undated_ms = 0u64;
    let mut sizes = Tally::default();
    let mut runs = 0u64;
    let mut frame_p99_us = None;
    let mut writes = Writes::default();
    let mut run_builds = Vec::new();
    let mut overall = Overall::default();
    // One run is added up and dropped before the next is read: a file may hold a megabytes of
    // samples, and keeping every run's would grow with the number of files.
    for (path, run) in picked
        .iter()
        .filter_map(|p| read::load(p).map(|run| (p, run)))
    {
        runs += 1;
        frame_p99_us = frame_p99_us.max(run.frame_p99_us);
        run_builds.push(RunBuild {
            file: path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
            build: run.build.clone(),
        });
        writes.add(run.writes);
        sizes.add_run(&run.samples);
        let mut own = Acc::default();
        for sample in &run.samples {
            own.add(sample);
            all.add(sample);
            buckets[bucket_of(sample.ships)].add(sample);
            states[usize::from(sample.working > 0)].add(sample);
            visibility[usize::from(sample.hidden)].add(sample);
            if !sample.counted {
                undated_ms = undated_ms.saturating_add(sample.dt_ms);
            } else if !sample.hidden {
                drawn.add(sample);
            }
        }
        overall.add(run.totals, &own);
    }
    let mut all = all.stats();
    overall.apply(&mut all);
    let visibility = visibility.map(|a| a.stats());
    let mut drawn = drawn.stats();
    if undated_ms == 0 && visibility[1].time_ms == 0 {
        copy_means(&all, &mut drawn);
    }
    Some(Report {
        runs,
        skipped: picked.len() as u64 - runs,
        all,
        from_totals: overall.from_totals,
        buckets: buckets.map(|a| a.stats()),
        states: states.map(|a| a.stats()),
        visibility,
        drawn,
        undated_ms,
        frame_p99_us,
        writes,
        sizes: sizes.sizes(),
        run_builds,
    })
}

#[cfg(test)]
mod tests;
