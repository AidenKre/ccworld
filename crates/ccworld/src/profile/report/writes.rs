//! The writes to the terminal of the runs read: a figure of its own, outside the frame time and
//! its budget, taken from each run's last summary (docs/decisions/0190).
//!
//! Must not know: files, or the other figures.

use std::fmt::Write as _;

/// What one run's summary says of its writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunWrites {
    /// Writes made.
    pub count: u64,
    /// Their mean time in microseconds.
    pub mean_us: u64,
    /// The 99th percentile of their time.
    pub p99_us: u64,
    /// The longest.
    pub max_us: u64,
}

/// The writes of all the runs together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Writes {
    /// Writes made in the runs that timed them.
    pub count: u64,
    /// Their microseconds, the means weighted by their counts.
    sum_us: u128,
    /// The worst 99th percentile of any run: separate percentiles cannot be merged, but the
    /// pooled one cannot be above the highest.
    pub p99_us: u64,
    /// The longest write of any run.
    pub max_us: u64,
    /// Runs that say nothing of their writes.
    pub runs_without: u64,
}

impl Writes {
    /// Adds one run.
    pub fn add(&mut self, run: Option<RunWrites>) {
        let Some(run) = run else {
            self.runs_without += 1;
            return;
        };
        self.count = self.count.saturating_add(run.count);
        let time = u128::from(run.mean_us) * u128::from(run.count);
        self.sum_us = self.sum_us.saturating_add(time);
        self.p99_us = self.p99_us.max(run.p99_us);
        self.max_us = self.max_us.max(run.max_us);
    }

    /// The mean time of a write; `None` when none was timed.
    pub fn mean_us(&self) -> Option<u64> {
        let mean = self.sum_us.checked_div(u128::from(self.count))?;
        Some(u64::try_from(mean).unwrap_or(u64::MAX))
    }

    /// The section of the text report, for a report of `runs` runs.
    pub fn text(&self, runs: u64) -> String {
        let mut out =
            "\nWrites to the terminal (on a thread of their own, after a frame is handed \
over: in no frame time above and not in its budget; no budget)\n"
                .to_string();
        match self.mean_us() {
            Some(mean) => writeln!(
                out,
                "  {} writes: mean {mean} us, p99 {} us (worst run), max {} us",
                self.count, self.p99_us, self.max_us
            ),
            None if self.runs_without == 0 => writeln!(out, "  none were made"),
            None => writeln!(out, "  the figure is missing"),
        }
        .ok();
        if self.runs_without > 0 {
            writeln!(
                out,
                "  missing from {} of {runs} run{}: written before the profiler timed writes, \
or ended before a first summary",
                self.runs_without,
                if runs == 1 { "" } else { "s" },
            )
            .ok();
        }
        out
    }

    /// The figures as a JSON object; the times are null when no write was timed.
    pub fn json(&self) -> String {
        let us = |v: u64| match self.count {
            0 => "null".to_string(),
            _ => v.to_string(),
        };
        format!(
            r#"{{"count":{},"mean_us":{},"p99_us":{},"max_us":{},"runs_without":{}}}"#,
            self.count,
            us(self.mean_us().unwrap_or(0)),
            us(self.p99_us),
            us(self.max_us),
            self.runs_without,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(count: u64, mean_us: u64, p99_us: u64, max_us: u64) -> RunWrites {
        RunWrites {
            count,
            mean_us,
            p99_us,
            max_us,
        }
    }

    #[test]
    fn runs_are_pooled_by_writes_with_the_worst_percentile_and_longest() {
        let mut w = Writes::default();
        w.add(Some(run(1, 100, 900, 900)));
        w.add(Some(run(3, 500, 600, 2_000)));
        assert_eq!(
            (w.count, w.mean_us(), w.p99_us, w.max_us),
            (4, Some(400), 900, 2_000)
        );
        assert_eq!(
            w.json(),
            r#"{"count":4,"mean_us":400,"p99_us":900,"max_us":2000,"runs_without":0}"#
        );
        let text = w.text(2);
        assert!(text.contains("  4 writes: mean 400 us, p99 900 us (worst run), max 2000 us\n"));
        assert!(!text.contains("missing"), "{text}");
    }

    #[test]
    fn a_report_of_runs_that_did_not_time_writes_says_the_figure_is_missing() {
        let mut w = Writes::default();
        w.add(None);
        assert_eq!(
            w.json(),
            r#"{"count":0,"mean_us":null,"p99_us":null,"max_us":null,"runs_without":1}"#
        );
        let text = w.text(1);
        assert!(text.contains("the figure is missing"), "{text}");
        assert!(
            text.contains("missing from 1 of 1 run: written before"),
            "{text}"
        );
        w.add(Some(run(2, 5, 6, 7)));
        assert!(w.text(2).contains("missing from 1 of 2 runs"));
    }

    #[test]
    fn a_run_that_wrote_nothing_is_not_one_that_did_not_time() {
        let mut w = Writes::default();
        w.add(Some(run(0, 0, 0, 0)));
        assert!(w.text(1).contains("none were made"));
        assert!(!w.text(1).contains("missing"));
    }
}
