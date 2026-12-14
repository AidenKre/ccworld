//! Tests that the report judges the time the picture was drawn on its own, beside the verdicts
//! of all time, on hand-written runs: one that meets the budgets only because of the time it
//! was hidden, one that meets them drawn, one never drawn and a run from before hidden ticks
//! were counted.

use super::*;

/// Ten seconds: four drawn with 3% CPU and 18 MB of footprint, then six hidden with 0.5% CPU
/// and 8 MB. All time averages 1.5% CPU and 12 MB, inside the budgets of both; the drawn time
/// is over the CPU budget and the footprint's mean and median, inside its p99. A summary says
/// the p99 of frame time was 8 ms.
fn flattered() -> Vec<String> {
    let mut lines = seconds(100, 10, |s, i| {
        let hidden = i > 4;
        s.cpu = Some((if hidden { 50 } else { 300 }, 1));
        s.footprint = Some(if hidden { 8_000_000 } else { 18_000_000 });
        s.frames = if hidden { 0 } else { 5 };
        s.hidden = Some(if hidden { 5 } else { 0 });
        s.fmean = if hidden { 0 } else { 600 };
        s.bytes = if hidden { 0 } else { 3000 };
    });
    lines.push(summary(20, 8000));
    lines
}

/// Ten seconds, four drawn and six hidden, in which the drawn time is as good as the hidden.
fn sound() -> Vec<String> {
    let mut lines = seconds(100, 10, |s, i| {
        let hidden = i > 4;
        s.cpu = Some((100, 1));
        s.footprint = Some(10_000_000);
        s.frames = if hidden { 0 } else { 5 };
        s.hidden = Some(if hidden { 5 } else { 0 });
        s.fmean = if hidden { 0 } else { 600 };
        s.bytes = if hidden { 0 } else { 3000 };
    });
    lines.push(summary(20, 8000));
    lines
}

/// The key, the drawn figure and the two verdicts of every figure that has a budget.
fn judged(report: &Report) -> Vec<(&'static str, Option<u64>, &'static str, &'static str)> {
    rows::rows(report)
        .iter()
        .zip(rows::drawn_rows(report))
        .filter(|(row, _)| row.budget.is_some())
        .map(|(row, drawn)| {
            let value = drawn.row.without.or(drawn.row.measured);
            (row.key, value, row.verdict().word(), drawn.verdict.word())
        })
        .collect()
}

/// The report of the run `lines`.
fn of(name: &str, lines: &[String]) -> Report {
    let dir = TempDir::new(name);
    write_run(&dir, 100, lines);
    build(&profile_dir(&dir), Select::All, 0).unwrap()
}

#[test]
fn a_run_that_meets_the_budgets_only_over_all_time_is_over_for_the_drawn_time() {
    let report = of("drawn-flattered", &flattered());
    assert_eq!((report.drawn.time_ms, report.undated_ms), (4000, 0));
    assert_eq!(
        judged(&report),
        [
            ("cpu_mean", Some(300), "met", "over"),
            ("footprint_mean", Some(18_000_000), "met", "over"),
            ("footprint_median", Some(18_000_000), "met", "over"),
            ("footprint_p99", Some(18_000_000), "met", "met"),
            ("frame_mean", Some(600), "met", "met"),
            ("frame_p99", Some(8000), "met", "met"),
            ("bytes_per_frame", Some(600), "met", "met"),
        ]
    );
}

#[test]
fn a_run_that_meets_the_budgets_drawn_is_met_for_both() {
    let report = of("drawn-sound", &sound());
    let got = judged(&report);
    assert_eq!(got.len(), 7);
    assert!(
        got.iter()
            .all(|(.., all, drawn)| all == drawn && *drawn == "met")
    );
    assert_eq!(got[0].1, Some(100));
}

#[test]
fn the_text_puts_the_drawn_verdicts_in_a_table_of_lines_that_fit_80_columns() {
    let text = render::text(&of("drawn-text", &flattered()));
    let at = text
        .lines()
        .position(|l| l.starts_with("Verdict for the drawn time alone"))
        .unwrap_or_else(|| panic!("{text}"));
    let lines: Vec<&str> = text.lines().skip(at).take(15).collect();
    let squeezed: Vec<String> = lines
        .iter()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    assert_eq!(
        squeezed[..9],
        [
            "Verdict for the drawn time alone (0h 00m 04s of 0h 00m 10s)",
            "figure drawn budget verdict",
            "CPU mean 3.00% < 2.00% over",
            "Footprint mean 18.00 MB < 15.00 MB over",
            "Footprint median 18.00 MB < 15.00 MB over",
            "Footprint p99 18.00 MB < 20.00 MB met",
            "Frame time mean 600 us < 3000 us met",
            "Frame time p99 8000 us <= 15000 us met",
            "Bytes per frame 600 B < 100000 B met",
        ]
    );
    assert!(
        squeezed[10].starts_with("Each figure is judged against the same budget"),
        "{text}"
    );
    let widest = text
        .lines()
        .skip(at)
        .take(15)
        .map(|l| l.chars().count())
        .max();
    assert!(widest <= Some(80), "{text}");
    let note = squeezed[10..15].join(" ");
    assert!(note.contains("no drawn time gives '-'"), "{note}");
    assert!(note.contains("has no minimum of drawn time"), "{note}");
    assert!(!text.contains("did not count hidden ticks"), "{text}");
    let main = text
        .lines()
        .position(|l| l.starts_with("CPU mean "))
        .unwrap();
    assert!(main < at, "the table of all time comes first");
}

#[test]
fn the_json_has_a_drawn_verdict_beside_each_verdict() {
    let json = render::json(&of("drawn-json", &flattered()));
    let cpu = r#"{"name":"cpu_mean","unit":"pct_x100","measured":150,"without_profiler":150,"budget":200,"verdict":"met","drawn_measured":300,"drawn_without_profiler":300,"drawn_verdict":"over"}"#;
    assert!(json.contains(cpu), "{json}");
    let p99 = r#""name":"frame_p99","unit":"us","measured":8000,"without_profiler":null,"budget":15000,"verdict":"met","drawn_measured":8000,"drawn_without_profiler":null,"drawn_verdict":"met"}"#;
    assert!(json.contains(p99), "{json}");
    let calls = r#""name":"footprint_calls","unit":"pct_x100","measured":0,"without_profiler":null,"budget":null,"verdict":"-","drawn_measured":0,"drawn_without_profiler":null,"drawn_verdict":"-"}"#;
    assert!(json.contains(calls), "{json}");
    assert!(
        json.contains(r#""drawn_verdict_ms":4000,"undated_ms":0,"#),
        "{json}"
    );
}

#[test]
fn a_run_never_drawn_has_no_drawn_verdict() {
    let lines = seconds(100, 4, |s, _| {
        s.cpu = Some((100, 1));
        s.footprint = Some(10_000_000);
        s.hidden = Some(5);
    });
    let report = of("drawn-never", &lines);
    let got = judged(&report);
    assert!(got.iter().all(|(.., drawn)| *drawn == "-"), "{got:?}");
    assert!(got.iter().all(|(_, value, ..)| value.is_none()), "{got:?}");
    assert_eq!(
        got.iter().find(|g| g.0 == "cpu_mean").map(|g| g.2),
        Some("met")
    );
    let text = render::text(&report);
    assert!(
        text.contains("The picture was never drawn in the time covered."),
        "{text}"
    );
    assert!(!text.contains("did not count hidden ticks"), "{text}");
    let json = render::json(&report);
    let cpu = r#""budget":200,"verdict":"met","drawn_measured":null,"drawn_without_profiler":null,"drawn_verdict":"-"}"#;
    assert!(json.contains(cpu), "{json}");
    assert!(
        json.contains(r#""drawn_verdict_ms":0,"undated_ms":0,"#),
        "{json}"
    );
}

#[test]
fn an_old_run_is_unknown_for_the_drawn_time_not_met() {
    let mut lines = seconds(100, 3, |s, _| {
        s.cpu = Some((100, 1));
        s.footprint = Some(10_000_000);
    });
    lines.push(summary(3, 5000));
    let report = of("drawn-old", &lines);
    assert_eq!((report.drawn.time_ms, report.undated_ms), (0, 3000));
    let got = judged(&report);
    assert!(
        got.iter()
            .all(|(.., all, drawn)| *all == "met" && *drawn == "unknown"),
        "{got:?}"
    );
    let text = render::text(&report);
    let section = text
        .split("Verdict for the drawn time alone")
        .nth(1)
        .unwrap();
    let row = section
        .lines()
        .find(|l| l.starts_with("CPU mean "))
        .unwrap();
    assert!(row.ends_with("unknown"), "{text}");
    assert!(
        text.contains("0h 00m 03s of the time covered is from runs that did not count hidden"),
        "{text}"
    );
    let json = render::json(&report);
    let cpu = r#""budget":200,"verdict":"met","drawn_measured":null,"drawn_without_profiler":null,"drawn_verdict":"unknown"}"#;
    assert!(json.contains(cpu), "{json}");
    assert!(
        json.contains(r#""drawn_verdict_ms":0,"undated_ms":3000,"#),
        "{json}"
    );
    // A figure with no budget has nothing to be unknown about.
    let p95 = r#""name":"cpu_p95","unit":"pct_x100","measured":100,"without_profiler":100,"budget":null,"verdict":"-","drawn_measured":null,"drawn_without_profiler":null,"drawn_verdict":"-"}"#;
    assert!(json.contains(p95), "{json}");
}

#[test]
fn an_old_run_beside_a_new_one_is_left_out_of_the_drawn_verdicts() {
    let dir = TempDir::new("drawn-mixed");
    write_run(&dir, 100, &seconds(100, 3, |s, _| s.cpu = Some((900, 1))));
    write_run(&dir, 200, &flattered());
    let report = build(&profile_dir(&dir), Select::All, 0).unwrap();
    assert_eq!((report.drawn.time_ms, report.undated_ms), (4000, 3000));
    assert_eq!(report.drawn.cpu_mean, Some(300));
    let text = render::text(&report);
    assert!(text.contains("is left out here"), "{text}");
}
