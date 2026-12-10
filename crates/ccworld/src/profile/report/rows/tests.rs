//! Tests for judging a figure against its budget: equal is met, the figure without the
//! profiler is the one judged, and a figure with no budget is not judged.

use super::*;
use crate::profile::report::figures::Stats;

fn row(measured: Option<u64>, without: Option<u64>, budget: Option<u64>) -> Row {
    Row {
        key: "k",
        name: "n",
        unit: Unit::Us,
        measured,
        without,
        budget,
    }
}

#[test]
fn a_figure_equal_to_its_budget_is_met_and_one_above_is_over() {
    assert_eq!(row(Some(99), None, Some(100)).verdict(), Verdict::Met);
    assert_eq!(row(Some(100), None, Some(100)).verdict(), Verdict::Met);
    assert_eq!(row(Some(101), None, Some(100)).verdict(), Verdict::Over);
}

#[test]
fn the_figure_without_the_profiler_is_the_one_judged() {
    assert_eq!(row(Some(150), Some(100), Some(100)).verdict(), Verdict::Met);
    assert_eq!(row(Some(50), Some(101), Some(100)).verdict(), Verdict::Over);
}

#[test]
fn no_budget_or_no_figure_is_not_judged() {
    assert_eq!(row(Some(1), None, None).verdict(), Verdict::None);
    assert_eq!(row(None, None, Some(100)).verdict(), Verdict::None);
    assert_eq!(row(None, None, None).verdict(), Verdict::None);
}

#[test]
fn verdicts_and_units_have_their_words() {
    assert_eq!(Verdict::Met.word(), "met");
    assert_eq!(Verdict::Over.word(), "over");
    assert_eq!(Verdict::None.word(), "-");
    let words = [
        Unit::PctX100,
        Unit::Bytes,
        Unit::Us,
        Unit::BytesSent,
        Unit::BytesPerS,
    ]
    .map(Unit::word);
    assert_eq!(words, ["pct_x100", "bytes", "us", "bytes", "bytes_per_s"]);
}

fn report() -> Report {
    let all = Stats {
        cpu_mean: Some(300),
        cpu_mean_wo: Some(200),
        cpu_p95: Some(1),
        cpu_p95_wo: Some(2),
        cpu_max: Some(3),
        cpu_max_wo: Some(4),
        cpu_own: Some(5),
        rss_mean: Some(6),
        rss_mean_wo: Some(7),
        rss_peak: Some(8),
        rss_peak_wo: Some(9),
        rss_own: Some(10),
        frame_mean_us: Some(3000),
        bytes_per_frame: Some(40_000),
        bytes_per_s: Some(12),
        ..Stats::default()
    };
    Report {
        runs: 1,
        skipped: 0,
        all,
        buckets: Default::default(),
        states: Default::default(),
        frame_p99_us: Some(10_001),
    }
}

#[test]
fn the_rows_carry_each_figure_and_the_budgets_of_constraints_md() {
    let got: Vec<_> = rows(&report())
        .iter()
        .map(|r| (r.key, r.measured, r.without, r.budget, r.verdict()))
        .collect();
    let met = Verdict::Met;
    let none = Verdict::None;
    assert_eq!(
        got,
        [
            ("cpu_mean", Some(300), Some(200), Some(200), met),
            ("cpu_p95", Some(1), Some(2), None, none),
            ("cpu_max", Some(3), Some(4), None, none),
            ("cpu_profiler", Some(5), None, None, none),
            ("rss_mean", Some(6), Some(7), None, none),
            ("rss_peak", Some(8), Some(9), None, none),
            ("rss_profiler", Some(10), None, None, none),
            ("frame_mean", Some(3000), None, Some(3000), met),
            ("frame_p99", Some(10_001), None, Some(10_000), Verdict::Over),
            ("bytes_per_frame", Some(40_000), None, Some(40_000), met),
            ("bytes_per_s", Some(12), None, None, none),
        ]
    );
}

#[test]
fn a_cpu_mean_over_two_percent_without_the_profiler_is_over() {
    let mut r = report();
    r.all.cpu_mean_wo = Some(201);
    assert_eq!(rows(&r)[0].verdict(), Verdict::Over);
}
