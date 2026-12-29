//! Tests that the CPU mean and resident memory come from a run's totals where it has them, how
//! such runs are put together with runs that have none, and what the report says when readings
//! are missing.

use super::*;

/// A final summary of `span_s` seconds in which `cpu_us` were used, 1 000 us a second of them
/// by the profiler, with 20 MB resident on average and 30 MB at most, 1 MB of it the
/// profiler's.
fn totals(span_s: u64, cpu_us: u64) -> String {
    format!(
        r#"{{"kind":"summary","final":true,"frames":0,"span_us":{},"cpu_us":{cpu_us},"span_self_wall_us":{},"span_log_us":0,"rss_mean":20000000,"rss_peak":30000000,"self_rss_est":1000000}}"#,
        span_s * 1_000_000,
        span_s * 1_000,
    )
}

/// The report of the runs `runs`, each given its own start.
fn of(name: &str, runs: &[Vec<String>]) -> Report {
    let dir = TempDir::new(name);
    for (i, lines) in (1..).zip(runs) {
        write_run(&dir, i * 100, lines);
    }
    build(&profile_dir(&dir), Select::All, 0).unwrap()
}

/// 100 s of which only the first 10 keep a CPU and a footprint reading, at 1% and 8 MB.
fn thinned_run() -> Vec<String> {
    seconds(100, 100, |s, i| {
        if i <= 10 {
            s.cpu = Some((100, 1));
            s.footprint = Some(8_000_000);
            s.rss = Some(10_000_000);
        }
        s.hidden = Some(0);
    })
}

#[test]
fn the_totals_of_a_run_stand_for_its_cpu_and_resident_memory() {
    let mut lines = thinned_run();
    // 3 s of CPU in 100 s is 3%, of which 0.1 s was the profiler's.
    lines.push(totals(100, 3_000_000));
    let report = of("report-totals", &[lines]);
    let a = &report.all;
    assert_eq!(report.from_totals, 1);
    assert_eq!(
        (a.cpu_mean, a.cpu_own, a.cpu_mean_wo),
        (Some(300), Some(10), Some(290))
    );
    assert_eq!(
        (a.rss_mean, a.rss_mean_wo, a.rss_peak, a.rss_peak_wo),
        (
            Some(20_000_000),
            Some(19_000_000),
            Some(30_000_000),
            Some(29_000_000)
        )
    );
    assert_eq!((a.cpu_read_ms, a.footprint_read_ms), (10_000, 10_000));
    // Never hidden, so the drawn time is all the time and is judged on the same figures.
    assert_eq!(report.drawn.cpu_mean_wo, Some(290));
    let rows = rows::rows(&report);
    assert_eq!(rows[0].verdict().word(), "over");
    assert_eq!(rows::drawn_rows(&report)[0].verdict.word(), "over");
    let text = render::text(&report);
    for said in [
        "from the totals of 1 of 1 run,",
        "CPU readings are missing: those left cover 0h 00m 10s",
        "0h 01m 40s (10.00%)",
        "Footprint readings are missing",
    ] {
        assert!(text.replace('\n', " ").contains(said), "{said}: {text}");
    }
    assert!(!text.contains("Drawn CPU readings"), "{text}");
    let json = render::json(&report);
    assert!(
        json.contains(r#""runs_from_totals":1,"cpu_readings_ms":10000,"footprint_readings_ms":10000,"drawn_cpu_readings_ms":10000"#),
        "{json}"
    );
}

#[test]
fn a_run_without_totals_counts_for_its_time_and_not_for_its_readings() {
    let mut with = seconds(100, 100, |s, _| s.cpu = Some((100, 1)));
    with.push(totals(100, 3_000_000));
    // 100 s at 1% of which only one sample in ten has a reading.
    let without = seconds(200, 100, |s, i| s.cpu = (i % 10 == 0).then_some((100, 1)));
    let report = of("report-totals-mixed", &[with, without]);
    assert_eq!((report.runs, report.from_totals), (2, 1));
    assert_eq!(report.all.cpu_mean, Some(200));
    let text = render::text(&report).replace('\n', " ");
    assert!(
        text.contains("So does the CPU mean of 1 run with no totals."),
        "{text}"
    );
}

#[test]
fn a_summary_without_the_totals_leaves_the_samples_to_speak() {
    let mut lines = seconds(100, 4, |s, _| s.cpu = Some((150, 1)));
    lines.push(summary(4, 7000));
    let report = of("report-totals-old", &[lines]);
    assert_eq!((report.from_totals, report.all.cpu_mean), (0, Some(150)));
    let text = render::text(&report);
    assert!(
        !text.contains("totals") && !text.contains("missing:"),
        "{text}"
    );
}

#[test]
fn a_drawn_verdict_on_part_of_the_readings_says_so() {
    let mut lines = seconds(100, 100, |s, i| {
        s.cpu = (i <= 10).then_some((100, 1));
        s.hidden = Some(if i > 50 { 5 } else { 0 });
        s.frames = u64::from(i <= 50);
    });
    lines.push(totals(100, 3_000_000));
    let report = of("report-totals-drawn", &[lines]);
    assert_eq!(report.drawn.cpu_mean, Some(100));
    let text = render::text(&report).replace('\n', " ");
    assert!(
        text.contains("Drawn CPU readings are missing: it is judged on those covering 0h 00m 10s"),
        "{text}"
    );
}

#[test]
fn readings_count_as_missing_under_95_percent_of_the_time() {
    for (readings, said) in [(95, false), (94, true)] {
        let lines = seconds(100, 100, |s, i| {
            s.cpu = (i <= readings).then_some((100, 1));
            s.footprint = (i <= readings).then_some(8_000_000);
        });
        let name = format!("report-totals-edge-{readings}");
        let text = render::text(&of(&name, &[lines]));
        assert_eq!(text.contains("CPU readings are missing"), said, "{text}");
        // The first line of a run here gives no spacing, so each of these stands for itself.
        assert!(!text.contains("Drawn CPU readings"), "{text}");
    }
}

#[test]
fn a_footprint_reading_covers_the_spacing_the_first_line_gives() {
    let mut lines = seconds(100, 100, |s, i| {
        s.footprint = (i % 4 == 0).then_some(8_000_000);
    });
    lines[0] = lines[0].replace(
        r#""cpu_every_s":1"#,
        r#""cpu_every_s":1,"footprint_every_s":2"#,
    );
    let report = of("report-totals-spacing", &[lines]);
    assert_eq!(report.all.footprint_read_ms, 50_000);
}
