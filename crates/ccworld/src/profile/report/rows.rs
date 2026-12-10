//! The report's figures, each beside its budget. The budgets are copies of the ones in
//! CONSTRAINTS.md ("Measured, not yet enforced"); a change there is a change here.
//!
//! Must not know: files, or how a row is drawn.

use super::Report;

/// CPU mean, percent of a core times 100: "under 2%".
const CPU_MEAN_BUDGET: u64 = 200;
/// Mean frame time in microseconds: "mean under 3 ms".
const FRAME_MEAN_BUDGET_US: u64 = 3_000;
/// 99th percentile of frame time in microseconds: "p99 at most 10 ms".
const FRAME_P99_BUDGET_US: u64 = 10_000;
/// Bytes per frame, mean: "mean under 100 KB = 100,000 B" (the 40,000 B of the 272 x 80 bench
/// test is that test's own cap, not the budget).
const BYTES_PER_FRAME_BUDGET: u64 = 100_000;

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
    /// At or under the budget.
    Met,
    /// Above it.
    Over,
    /// There is no budget, or no figure to judge.
    None,
}

impl Verdict {
    /// The word shown: `met`, `over` or `-`.
    pub fn word(self) -> &'static str {
        match self {
            Verdict::Met => "met",
            Verdict::Over => "over",
            Verdict::None => "-",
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
    /// The most it may be, from CONSTRAINTS.md.
    pub budget: Option<u64>,
}

impl Row {
    /// Judged on the figure without the profiler where there is one. A figure equal to its
    /// budget is met.
    pub fn verdict(&self) -> Verdict {
        match (self.without.or(self.measured), self.budget) {
            (Some(value), Some(budget)) if value <= budget => Verdict::Met,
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
    budget: Option<u64>,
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

/// The rows of the whole report, in the order they are shown.
pub fn rows(report: &Report) -> Vec<Row> {
    let a = &report.all;
    let with_budget = |row: Row, budget| Row {
        budget: Some(budget),
        ..row
    };
    vec![
        split(
            ("cpu_mean", "CPU mean"),
            Unit::PctX100,
            (a.cpu_mean, a.cpu_mean_wo),
            Some(CPU_MEAN_BUDGET),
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
        with_budget(
            plain("frame_mean", "Frame time mean", Unit::Us, a.frame_mean_us),
            FRAME_MEAN_BUDGET_US,
        ),
        with_budget(
            plain("frame_p99", "Frame time p99", Unit::Us, report.frame_p99_us),
            FRAME_P99_BUDGET_US,
        ),
        with_budget(
            plain(
                "bytes_per_frame",
                "Bytes per frame",
                Unit::BytesSent,
                a.bytes_per_frame,
            ),
            BYTES_PER_FRAME_BUDGET,
        ),
        plain(
            "bytes_per_s",
            "Bytes per second",
            Unit::BytesPerS,
            a.bytes_per_s,
        ),
    ]
}

#[cfg(test)]
mod tests;
