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
use super::totals::Totals;
use super::writes::RunWrites;
use crate::sys;

/// The longest run file read: the cap on what the sampler writes, with room for a file the
/// sampler had not yet thinned.
const MAX_READ: u64 = 2 * MAX_FILE_BYTES;
/// The interval of a run whose first line is missing or does not say.
const DEFAULT_INTERVAL_MS: u64 = 1000;
/// The time between footprint readings of a run whose first line does not say.
const DEFAULT_FOOTPRINT_MS: u64 = 11_000;
/// The build of a run whose header is missing or predates the field.
const UNKNOWN_BUILD: &str = "unknown";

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
    /// Milliseconds the CPU figure was averaged over; 0 without one.
    pub cpu_read_ms: u64,
    /// Resident memory in bytes.
    pub rss: Option<u64>,
    /// Memory footprint in bytes.
    pub footprint: Option<u64>,
    /// Milliseconds from the previous footprint reading (from the start for the first): what
    /// a footprint stands for, since one is not read in every sample.
    pub footprint_ms: u64,
    /// Milliseconds of `footprint_ms` that a reading made as often as the run says covers;
    /// less than it where readings are missing.
    pub footprint_read_ms: u64,
    /// The time footprint readings that started a process took since the previous sample.
    pub footprint_call_us: u64,
    /// Frames drawn.
    pub frames: u64,
    /// Whether the picture was hidden for most of the sample: more ticks drew nothing than
    /// frames were drawn. A run written before the profiler counted hidden ticks has none, so
    /// every sample of it reads as drawn.
    pub hidden: bool,
    /// Whether the line says how many ticks drew nothing, even if the answer is none. A line
    /// without the member is read as drawn but cannot be known to have been.
    pub counted: bool,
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
    /// The window's columns and rows, when the line says both and neither is zero, as both
    /// are before the first frame.
    pub size: Option<(u64, u64)>,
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
    /// The build its header names, `unknown` when it does not.
    pub build: String,
    /// The writes its last summary counted; `None` when it has no summary that says.
    pub writes: Option<RunWrites>,
    /// The exact figures of its last summary, if it has them.
    pub totals: Option<Totals>,
}

/// A whole number member of `line`.
fn num(line: &Value, name: &str) -> Option<u64> {
    line.get(name).and_then(Value::as_u64)
}

/// The totals in the summary `line`, if it has them.
fn totals(line: &Value) -> Option<Totals> {
    let own = num(line, "span_self_wall_us")?.saturating_add(num(line, "span_log_us").unwrap_or(0));
    let cpu_us = num(line, "cpu_us")?;
    Some(Totals {
        span_us: num(line, "span_us").filter(|span| *span > 0)?,
        cpu_us,
        own_us: own.min(cpu_us),
        rss: num(line, "rss_mean")
            .zip(num(line, "rss_peak"))
            .map(|(mean, peak)| (mean, peak, num(line, "self_rss_est").unwrap_or(0))),
    })
}

/// What the samples before the next one add up to.
#[derive(Default)]
struct Before {
    /// When the last one was taken.
    t_ms: u64,
    /// The debug log's running total.
    log_us: u64,
    /// When the footprint was last read.
    footprint_t_ms: u64,
    /// The running total of the footprint calls.
    footprint_call_us: u64,
}

/// The sample `line` holds, `prev` being what the ones before it say.
fn sample(line: &Value, (interval_ms, every_ms): (u64, u64), prev: &mut Before) -> Sample {
    let t_ms = num(line, "t_ms").unwrap_or(prev.t_ms);
    let log_total = num(line, "log_busy_us");
    let log_busy_us = log_total.map_or(0, |total| total.saturating_sub(prev.log_us));
    let dt_ms = t_ms.saturating_sub(prev.t_ms);
    let footprint = num(line, "footprint");
    let footprint_ms = footprint.map_or(0, |_| t_ms.saturating_sub(prev.footprint_t_ms));
    let call_total = num(line, "self_footprint_wall_total_us");
    let footprint_call_us =
        call_total.map_or(0, |total| total.saturating_sub(prev.footprint_call_us));
    prev.t_ms = t_ms.max(prev.t_ms);
    prev.log_us = log_total.unwrap_or(prev.log_us);
    prev.footprint_call_us = call_total.unwrap_or(prev.footprint_call_us);
    if footprint.is_some() {
        prev.footprint_t_ms = prev.t_ms;
    }
    // The sample a run writes as it quits covers only the time since the one before.
    let interval_ms = if dt_ms > 0 {
        interval_ms.min(dt_ms)
    } else {
        interval_ms
    };
    let n = |name| num(line, name).unwrap_or(0);
    let cpu_read_ms = num(line, "cpu_pct_x100").map_or(0, |_| {
        num(line, "cpu_window_s")
            .filter(|s| *s > 0)
            .map_or(interval_ms, |s| s.saturating_mul(1000))
    });
    Sample {
        dt_ms,
        interval_ms,
        cpu_pct_x100: num(line, "cpu_pct_x100"),
        cpu_window_s: num(line, "cpu_window_s"),
        cpu_read_ms,
        rss: num(line, "rss"),
        footprint,
        footprint_ms,
        footprint_read_ms: footprint_ms.min(every_ms),
        footprint_call_us,
        frames: n("frames"),
        hidden: n("hidden_ticks") > n("frames"),
        counted: num(line, "hidden_ticks").is_some(),
        bytes: n("bytes"),
        frame_mean_us: n("frame_mean_us"),
        phase_mean_us: MEAN.map(n),
        ships: n("ships"),
        working: n("working"),
        size: num(line, "cols")
            .zip(num(line, "rows"))
            .filter(|(cols, rows)| *cols > 0 && *rows > 0),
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
    let mut every_ms = DEFAULT_FOOTPRINT_MS;
    let mut samples = Vec::new();
    let mut summary: Option<Value> = None;
    let mut build = UNKNOWN_BUILD.to_string();
    let mut prev = Before::default();
    for line in text.lines().filter_map(|l| parse(l).ok()) {
        match line.get("kind").and_then(Value::as_str) {
            Some("run") => {
                interval_ms = num(&line, "interval_ms")
                    .filter(|ms| *ms > 0)
                    .unwrap_or(DEFAULT_INTERVAL_MS);
                every_ms = num(&line, "footprint_every_s")
                    .filter(|s| *s > 0)
                    .map_or(DEFAULT_FOOTPRINT_MS, |s| s.saturating_mul(1000));
                if let Some(named) = line.get("build").and_then(Value::as_str) {
                    build = named.to_string();
                }
            }
            Some("sample") => samples.push(sample(&line, (interval_ms, every_ms), &mut prev)),
            Some("summary") => summary = Some(line),
            _ => {}
        }
    }
    let writes = summary.as_ref().and_then(|s| {
        Some(RunWrites {
            count: num(s, "writes")?,
            mean_us: num(s, "write_mean_us")?,
            p99_us: num(s, "write_p99_us")?,
            max_us: num(s, "write_max_us")?,
        })
    });
    let totals = summary.as_ref().and_then(totals);
    let frame_p99_us = summary
        .filter(|s| num(s, "frames").is_some_and(|f| f > 0))
        .and_then(|s| num(&s, "frame_p99_us"));
    Run {
        samples,
        frame_p99_us,
        build,
        writes,
        totals,
    }
}

#[cfg(test)]
mod tests;
