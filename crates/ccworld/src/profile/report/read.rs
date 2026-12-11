//! One run file read into the samples a report adds up. Lines are read with `ccworld_json`
//! and the file with the `sys` reader; a line that does not parse (a last line cut short by a
//! kill) is passed over.
//!
//! Must not know: how samples are added up or shown.

use std::path::Path;

use ccworld_json::{Value, parse};

use super::super::counters::PHASES;
use super::super::files::MAX_FILE_BYTES;
use super::super::summary::MEAN;
use crate::sys;

/// The longest run file read: the cap on what the sampler writes, with room for a file the
/// sampler had not yet thinned.
const MAX_READ: u64 = 2 * MAX_FILE_BYTES;
/// The interval of a run whose first line is missing or does not say.
const DEFAULT_INTERVAL_MS: u64 = 1000;

/// One sample line, with the time it stands for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sample {
    /// Milliseconds from the previous sample (from the start for the first): what the sample
    /// stands for when thinning has dropped the ones between.
    pub dt_ms: u64,
    /// Milliseconds the sample's own figures cover: the run's interval, or `dt_ms` where that
    /// is shorter, as it is for the last sample of a run that quit.
    pub interval_ms: u64,
    /// CPU use over the window, percent of a core times 100.
    pub cpu_pct_x100: Option<u64>,
    /// Seconds that CPU figure was averaged over.
    pub cpu_window_s: Option<u64>,
    /// Resident memory in bytes.
    pub rss: Option<u64>,
    /// Frames drawn.
    pub frames: u64,
    /// Bytes sent to the terminal.
    pub bytes: u64,
    /// Mean frame time in microseconds.
    pub frame_mean_us: u64,
    /// Mean time of each phase of a frame, in microseconds.
    pub phase_mean_us: [u64; PHASES],
    /// Ships on the map.
    pub ships: u64,
    /// Ships working.
    pub working: u64,
    /// The profiler's own wall-clock time this cycle, in microseconds.
    pub self_wall_us: u64,
    /// The profiler's estimate of its own buffers, in bytes.
    pub self_rss_est: u64,
    /// What the debug log's writer was busy since the previous sample, in microseconds.
    pub log_busy_us: u64,
}

/// A run file as far as a report needs it.
#[derive(Debug, PartialEq, Eq)]
pub struct Run {
    /// Its samples, in time order.
    pub samples: Vec<Sample>,
    /// The 99th percentile of frame time in its last summary, if it has one.
    pub frame_p99_us: Option<u64>,
}

/// A whole number member of `line`.
fn num(line: &Value, name: &str) -> Option<u64> {
    line.get(name).and_then(Value::as_u64)
}

/// The sample `line` holds, `prev_t_ms` and `prev_log_us` being those of the one before it.
fn sample(line: &Value, interval_ms: u64, prev: &mut (u64, u64)) -> Sample {
    let t_ms = num(line, "t_ms").unwrap_or(prev.0);
    let log_total = num(line, "log_busy_us");
    let log_busy_us = log_total.map_or(0, |total| total.saturating_sub(prev.1));
    let dt_ms = t_ms.saturating_sub(prev.0);
    *prev = (t_ms.max(prev.0), log_total.unwrap_or(prev.1));
    // The sample a run writes as it quits covers only the time since the one before.
    let interval_ms = if dt_ms > 0 {
        interval_ms.min(dt_ms)
    } else {
        interval_ms
    };
    let n = |name| num(line, name).unwrap_or(0);
    Sample {
        dt_ms,
        interval_ms,
        cpu_pct_x100: num(line, "cpu_pct_x100"),
        cpu_window_s: num(line, "cpu_window_s"),
        rss: num(line, "rss"),
        frames: n("frames"),
        bytes: n("bytes"),
        frame_mean_us: n("frame_mean_us"),
        phase_mean_us: MEAN.map(n),
        ships: n("ships"),
        working: n("working"),
        self_wall_us: n("self_wall_us"),
        self_rss_est: n("self_rss_est"),
        log_busy_us,
    }
}

/// Reads the run file at `path`. `None` when it cannot be read or holds no sample.
pub fn load(path: &Path) -> Option<Run> {
    let text = sys::read_capped(path, MAX_READ).ok().flatten()?;
    Some(parse_run(&text)).filter(|run| !run.samples.is_empty())
}

/// The run `text` holds.
fn parse_run(text: &str) -> Run {
    let mut interval_ms = DEFAULT_INTERVAL_MS;
    let mut samples = Vec::new();
    let mut summary: Option<Value> = None;
    let mut prev = (0, 0);
    for line in text.lines().filter_map(|l| parse(l).ok()) {
        match line.get("kind").and_then(Value::as_str) {
            Some("run") => {
                interval_ms = num(&line, "interval_ms")
                    .filter(|ms| *ms > 0)
                    .unwrap_or(DEFAULT_INTERVAL_MS);
            }
            Some("sample") => samples.push(sample(&line, interval_ms, &mut prev)),
            Some("summary") => summary = Some(line),
            _ => {}
        }
    }
    let frame_p99_us = summary
        .filter(|s| num(s, "frames").is_some_and(|f| f > 0))
        .and_then(|s| num(&s, "frame_p99_us"));
    Run {
        samples,
        frame_p99_us,
    }
}

#[cfg(test)]
mod tests;
