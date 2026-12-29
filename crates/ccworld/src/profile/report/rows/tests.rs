//! Tests for judging a figure against its budget: equal is judged by the budget's wording,
//! the figure without the
//! profiler is the one judged, and a figure with no budget is not judged.

use super::*;
use crate::profile::report::Writes;
use crate::profile::report::figures::Stats;

fn row(measured: Option<u64>, without: Option<u64>, budget: Option<u64>) -> Row {
    Row {
        key: "k",
        name: "n",
        unit: Unit::Us,
        measured,
        without,
        budget: budget.map(|limit| Budget { limit, ..FRAME_P99 }),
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
    assert_eq!(Verdict::Unknown.word(), "unknown");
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
        bytes_per_frame: Some(100_000),
        bytes_per_s: Some(12),
        ..Stats::default()
    };
    Report {
        runs: 1,
        skipped: 0,
        all,
        from_totals: 0,
        buckets: Default::default(),
        states: Default::default(),
        visibility: Default::default(),
        drawn: Stats::default(),
        undated_ms: 0,
        frame_p99_us: Some(15_001),
        writes: Writes::default(),
        sizes: crate::profile::report::sizes::Sizes::default(),
        run_builds: Vec::new(),
    }
}

#[test]
fn the_rows_carry_each_figure_and_the_budgets_of_constraints_md() {
    let got: Vec<_> = rows(&report())
        .iter()
        .map(|r| {
            let limit = r.budget.map(|b| b.limit);
            (r.key, r.measured, r.without, limit, r.verdict())
        })
        .collect();
    let none = Verdict::None;
    assert_eq!(
        got,
        [
            ("cpu_mean", Some(300), Some(200), Some(200), Verdict::Over),
            ("cpu_p95", Some(1), Some(2), None, none),
            ("cpu_max", Some(3), Some(4), None, none),
            ("cpu_profiler", Some(5), None, None, none),
            ("rss_mean", Some(6), Some(7), None, none),
            ("rss_peak", Some(8), Some(9), None, none),
            ("rss_profiler", Some(10), None, None, none),
            ("footprint_mean", None, None, Some(15_000_000), none),
            ("footprint_median", None, None, Some(15_000_000), none),
            ("footprint_p99", None, None, Some(20_000_000), none),
            ("footprint_calls", None, None, None, none),
            ("frame_mean", Some(3000), None, Some(3000), Verdict::Over),
            ("frame_p99", Some(15_001), None, Some(15_000), Verdict::Over),
            (
                "bytes_per_frame",
                Some(100_000),
                None,
                Some(100_000),
                Verdict::Over
            ),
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

/// The verdict of the row `key` when its figure is `value`, with `edit` setting the figure.
fn verdict_at(key: &str, edit: impl Fn(&mut Report, u64), value: u64) -> Verdict {
    let mut r = report();
    edit(&mut r, value);
    rows(&r)
        .iter()
        .find(|row| row.key == key)
        .unwrap()
        .verdict()
}

#[test]
fn each_budget_judges_its_edge_by_its_own_wording() {
    let bytes = |r: &mut Report, v| r.all.bytes_per_frame = Some(v);
    assert_eq!(verdict_at("bytes_per_frame", bytes, 99_999), Verdict::Met);
    assert_eq!(verdict_at("bytes_per_frame", bytes, 100_000), Verdict::Over);
    // The 40,000 B cap of the bench test is not the budget.
    assert_eq!(verdict_at("bytes_per_frame", bytes, 40_001), Verdict::Met);
    let mean = |r: &mut Report, v| r.all.frame_mean_us = Some(v);
    assert_eq!(verdict_at("frame_mean", mean, 2999), Verdict::Met);
    assert_eq!(verdict_at("frame_mean", mean, 3000), Verdict::Over);
    let p99 = |r: &mut Report, v| r.frame_p99_us = Some(v);
    assert_eq!(verdict_at("frame_p99", p99, 15_000), Verdict::Met);
    assert_eq!(verdict_at("frame_p99", p99, 15_001), Verdict::Over);
    let cpu = |r: &mut Report, v| r.all.cpu_mean_wo = Some(v);
    assert_eq!(verdict_at("cpu_mean", cpu, 199), Verdict::Met);
    assert_eq!(verdict_at("cpu_mean", cpu, 200), Verdict::Over);
}

#[test]
fn the_footprint_rows_are_judged_as_measured_against_the_memory_budgets() {
    let mut report = report();
    report.all.footprint_mean = Some(14_999_999);
    report.all.footprint_median = Some(15_000_000);
    report.all.footprint_p99 = Some(19_999_999);
    report.all.footprint_calls = Some(8);
    let all = rows(&report);
    let of = |key| {
        let row = all.iter().find(|r| r.key == key).unwrap();
        (row.measured, row.without, row.verdict())
    };
    assert_eq!(of("footprint_mean"), (Some(14_999_999), None, Verdict::Met));
    assert_eq!(
        of("footprint_median"),
        (Some(15_000_000), None, Verdict::Over)
    );
    assert_eq!(of("footprint_p99"), (Some(19_999_999), None, Verdict::Met));
    assert_eq!(of("footprint_calls"), (Some(8), None, Verdict::None));
}

#[test]
fn the_drawn_rows_are_judged_on_the_drawn_figures_and_only_where_there_is_drawn_time() {
    let mut r = report();
    r.drawn = Stats {
        time_ms: 1000,
        cpu_mean_wo: Some(199),
        frame_mean_us: Some(3000),
        ..Stats::default()
    };
    let got: Vec<_> = drawn_rows(&r)
        .iter()
        .map(|d| (d.row.key, d.row.without.or(d.row.measured), d.verdict))
        .filter(|(k, ..)| ["cpu_mean", "frame_mean", "frame_p99", "cpu_p95"].contains(k))
        .collect();
    assert_eq!(
        got,
        [
            ("cpu_mean", Some(199), Verdict::Met),
            ("cpu_p95", None, Verdict::None),
            ("frame_mean", Some(3000), Verdict::Over),
            ("frame_p99", Some(15_001), Verdict::Over),
        ]
    );
    r.drawn = Stats::default();
    let none: Vec<_> = drawn_rows(&r).iter().map(|d| d.verdict).collect();
    assert!(none.iter().all(|v| *v == Verdict::None), "{none:?}");
    assert!(drawn_rows(&r).iter().all(|d| d.row.measured.is_none()));
    r.undated_ms = 1;
    let unknown = drawn_rows(&r)
        .iter()
        .filter(|d| d.verdict == Verdict::Unknown)
        .count();
    assert_eq!(unknown, 7);
}
