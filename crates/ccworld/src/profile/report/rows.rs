//! The report's figures, each beside its budget from the table in `bench::budget`.
//!
//! Must not know: files, or how a row is drawn.

use super::Report;
use super::figures::Stats;
use crate::bench::budget::{
    BYTES_PER_FRAME, Budget, CPU_MEAN, FOOTPRINT_MEAN, FOOTPRINT_MEDIAN, FOOTPRINT_P99, FRAME_MEAN,
    FRAME_P99,
};

/// What a figure is counted in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// Percent of one core times 100.
    PctX100,
    /// Bytes of memory.
    Bytes,
    /// Microseconds.
    Us,
    /// Bytes sent.
    BytesSent,
    /// Bytes sent per second.
    BytesPerS,
}

impl Unit {
    /// The word `--json` gives.
    pub fn word(self) -> &'static str {
        match self {
            Unit::PctX100 => "pct_x100",
            Unit::Bytes | Unit::BytesSent => "bytes",
            Unit::Us => "us",
            Unit::BytesPerS => "bytes_per_s",
        }
    }
}

/// Whether a figure is within its budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Within the budget.
    Met,
    /// Not within it.
    Over,
    /// There is no budget, or no figure to judge.
    None,
    /// The run files do not say enough to judge it: they predate the count of hidden ticks.
    Unknown,
}

impl Verdict {
    /// The word shown: `met`, `over`, `unknown` or `-`.
    pub fn word(self) -> &'static str {
        match self {
            Verdict::Met => "met",
            Verdict::Over => "over",
            Verdict::None => "-",
            Verdict::Unknown => "unknown",
        }
    }
}

/// One line of the report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The name `--json` gives it.
    pub key: &'static str,
    /// The name shown.
    pub name: &'static str,
    /// What it is counted in.
    pub unit: Unit,
    /// As measured.
    pub measured: Option<u64>,
    /// Without the profiler and the debug log; `None` for a figure they do not touch.
    pub without: Option<u64>,
    /// The budget CONSTRAINTS.md states for it.
    pub budget: Option<Budget>,
}

impl Row {
    /// Judged on the figure without the profiler where there is one, by the budget's own
    /// wording: a figure equal to an "under" budget is over.
    pub fn verdict(&self) -> Verdict {
        match (self.without.or(self.measured), self.budget) {
            (Some(value), Some(budget)) if budget.holds(value) => Verdict::Met,
            (Some(_), Some(_)) => Verdict::Over,
            _ => Verdict::None,
        }
    }
}

/// A row with no budget and no split.
fn plain(key: &'static str, name: &'static str, unit: Unit, value: Option<u64>) -> Row {
    Row {
        key,
        name,
        unit,
        measured: value,
        without: None,
        budget: None,
    }
}

/// A row of a figure the profiler's own cost is taken out of.
fn split(
    (key, name): (&'static str, &'static str),
    unit: Unit,
    (measured, without): (Option<u64>, Option<u64>),
    budget: Option<Budget>,
) -> Row {
    Row {
        key,
        name,
        unit,
        measured,
        without,
        budget,
    }
}

/// The footprint's rows: as measured, the profiler in it, and what reading it took.
fn footprint(a: &Stats) -> [Row; 4] {
    let held = |key, name, value, budget| Row {
        budget: Some(budget),
        ..plain(key, name, Unit::Bytes, value)
    };
    [
        held(
            "footprint_mean",
            "Footprint mean",
            a.footprint_mean,
            FOOTPRINT_MEAN,
        ),
        held(
            "footprint_median",
            "Footprint median",
            a.footprint_median,
            FOOTPRINT_MEDIAN,
        ),
        held(
            "footprint_p99",
            "Footprint p99",
            a.footprint_p99,
            FOOTPRINT_P99,
        ),
        plain(
            "footprint_calls",
            "Footprint calls, wall time",
            Unit::PctX100,
            a.footprint_calls,
        ),
    ]
}

/// The rows of the whole report, in the order they are shown.
pub fn rows(report: &Report) -> Vec<Row> {
    rows_of(&report.all, report.frame_p99_us)
}

/// A row of the report as it reads for the drawn time alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawnRow {
    /// The figure for the drawn time; every figure of it is `None` when there is none.
    pub row: Row,
    /// Judged as the row of all time is, but only where there is drawn time to judge. It is
    /// `Unknown` for a budgeted row when the only time that could have been drawn is in runs
    /// that did not count hidden ticks, and `None` when the picture was never drawn.
    pub verdict: Verdict,
}

/// The rows of [`rows`], in the same order, for the drawn time alone. No minimum of drawn time
/// is asked for: the report has no rule for a run too short to judge. Frames are only made
/// while the picture is drawn, so the p99 of frame time is the one figure of all time.
pub fn drawn_rows(report: &Report) -> Vec<DrawnRow> {
    let judged = report.drawn.time_ms > 0;
    rows_of(&report.drawn, report.frame_p99_us.filter(|_| judged))
        .into_iter()
        .map(|row| {
            let verdict = match (row.budget, judged) {
                (Some(_), true) => row.verdict(),
                (Some(_), false) if report.undated_ms > 0 => Verdict::Unknown,
                (None, _) | (Some(_), false) => Verdict::None,
            };
            DrawnRow { row, verdict }
        })
        .collect()
}

/// The rows for the figures `a` and the 99th percentile of frame time.
fn rows_of(a: &Stats, frame_p99_us: Option<u64>) -> Vec<Row> {
    let with_budget = |row: Row, budget| Row {
        budget: Some(budget),
        ..row
    };
    let mut all = vec![
        split(
            ("cpu_mean", "CPU mean"),
            Unit::PctX100,
            (a.cpu_mean, a.cpu_mean_wo),
            Some(CPU_MEAN),
        ),
        split(
            ("cpu_p95", "CPU p95 of windows"),
            Unit::PctX100,
            (a.cpu_p95, a.cpu_p95_wo),
            None,
        ),
        split(
            ("cpu_max", "CPU max of windows"),
            Unit::PctX100,
            (a.cpu_max, a.cpu_max_wo),
            None,
        ),
        plain(
            "cpu_profiler",
            "CPU of profiler and debug log (estimate)",
            Unit::PctX100,
            a.cpu_own,
        ),
        split(
            ("rss_mean", "RSS mean"),
            Unit::Bytes,
            (a.rss_mean, a.rss_mean_wo),
            None,
        ),
        split(
            ("rss_peak", "RSS peak"),
            Unit::Bytes,
            (a.rss_peak, a.rss_peak_wo),
            None,
        ),
        plain(
            "rss_profiler",
            "RSS of profiler (estimate)",
            Unit::Bytes,
            a.rss_own,
        ),
    ];
    all.extend(footprint(a));
    all.extend([
        with_budget(
            plain("frame_mean", "Frame time mean", Unit::Us, a.frame_mean_us),
            FRAME_MEAN,
        ),
        with_budget(
            plain("frame_p99", "Frame time p99", Unit::Us, frame_p99_us),
            FRAME_P99,
        ),
        with_budget(
            plain(
                "bytes_per_frame",
                "Bytes per frame",
                Unit::BytesSent,
                a.bytes_per_frame,
            ),
            BYTES_PER_FRAME,
        ),
        plain(
            "bytes_per_s",
            "Bytes per second",
            Unit::BytesPerS,
            a.bytes_per_s,
        ),
    ]);
    all
}

#[cfg(test)]
mod tests;
