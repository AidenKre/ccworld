//! Tests for figures, the smallest-of-3 rule and the verdict lines.

use super::*;
use crate::bench::schedule::Schedule;
use crate::bench::{Profile, STARTUP_FRAMES, measure_profile, run_bench, run_bench_at};

fn stats(mean: u64, p95: u64, p99: u64, max: u64) -> Stats {
    Stats {
        mean,
        p95,
        p99,
        max,
    }
}

fn brief(figures: &[Figure]) -> Vec<(&'static str, u64, Option<&'static str>)> {
    figures.iter().map(|f| (f.key, f.value, f.budget)).collect()
}

#[test]
fn steady_frames_judge_the_means_and_the_p99_only() {
    let figures = steady(
        "w",
        1_000,
        stats(1, 2, 3, 4),
        stats(100, 6, 7, 8),
        stats(9, 10, 11, 12),
    );
    assert_eq!(
        brief(&figures),
        [
            ("frame_mean", 1, Some("frame_mean")),
            ("frame_p99", 3, Some("frame_p99")),
            ("cells_mean", 100, None),
            ("cells_p95", 6, None),
            ("changed_cells", 1_000, Some("changed_cells")),
            ("bytes_per_frame", 9, Some("bytes_per_frame")),
            ("bytes_p95", 10, None),
            ("bytes_max", 12, None),
        ]
    );
    assert!(figures.iter().all(|f| f.scenario == "w"));
}

#[test]
fn the_share_of_changed_cells_is_rounded_up() {
    assert_eq!(share_x100(2_177, 1, 21_760), 1_001);
    assert_eq!(share_x100(0, 0, 21_760), 0);
}

#[test]
fn a_mean_half_a_cell_over_10_percent_is_over_the_budget() {
    // 435,300 cells in 200 frames: 2,176.5 a frame, 10.002% of 272 x 80.
    let share = share_x100(435_300, 200, 21_760);
    assert_eq!(share, 1_001);
    assert!(!budget::CHANGED_CELLS.holds(share));
    assert_eq!(share_x100(435_200, 200, 21_760), 1_000);
}

#[test]
fn start_up_frames_are_recorded_and_not_judged() {
    let figures = startup("s", stats(1, 0, 0, 2), stats(3, 0, 0, 4), stats(5, 0, 0, 6));
    assert_eq!(
        brief(&figures),
        [
            ("frame_us_mean", 1, None),
            ("frame_us_max", 2, None),
            ("cells_mean", 3, None),
            ("cells_max", 4, None),
            ("bytes_mean", 5, None),
            ("bytes_max", 6, None),
        ]
    );
}

#[test]
fn the_smallest_time_is_kept_and_other_figures_are_the_first_runs() {
    let run = |us, ms, bytes| {
        vec![
            Figure::judged(&budget::FRAME_MEAN, "a", us),
            Figure::judged(&budget::FIRST_FRAME, "a", ms),
            Figure::judged(&budget::BYTES_PER_FRAME, "a", bytes),
            Figure::judged(&budget::FRAME_MEAN, "b", us + 100),
        ]
    };
    let mut best = run(30, 20, 7);
    keep_smallest_times(&mut best, &run(10, 40, 5));
    keep_smallest_times(&mut best, &run(20, 15, 3));
    let values: Vec<u64> = best.iter().map(|f| f.value).collect();
    assert_eq!(values, [10, 15, 7, 110]);
}

#[test]
fn verdict_lines_name_the_figure_its_value_and_its_limit() {
    let figures = [
        Figure::judged(&budget::FRAME_MEAN, "a", 2_999),
        Figure::judged(&budget::CHANGED_CELLS, "a", 1_001),
        Figure::recorded("rss", "a", 5, Unit::Kb),
    ];
    let mut out = Vec::new();
    assert!(write_verdicts(&figures, &mut out).unwrap());
    let text = String::from_utf8(out).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines[..3],
        [
            "ok · frame_mean · a · 2999 us · under 3000 us",
            "over · changed_cells · a · 10.01% · at most 10.00%",
            "recorded · rss · a · 5 KB · no limit",
        ]
    );
    assert_eq!(lines[3], "not measured · frame_p99 · at most 10000 us");
    assert_eq!(lines.len(), 3 + ALL.len() + DECIDED.len() - 2);
}

#[test]
fn a_memory_budget_with_no_figure_says_it_was_not_measured() {
    let mut out = Vec::new();
    write_verdicts(&[], &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    for line in [
        "not measured · footprint_mean · under 15000000 B\n",
        "not measured · footprint_median · under 15000000 B\n",
        "not measured · footprint_p99 · under 20000000 B\n",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
}

#[test]
fn nothing_over_is_not_a_failure_even_with_budgets_not_measured() {
    let figures = [Figure::judged(&budget::HOOK, "a", 50)];
    let mut out = Vec::new();
    assert!(!write_verdicts(&figures, &mut out).unwrap());
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with("ok · hook · a · 50 ms · at most 50 ms\n"));
    assert!(!text.contains("not measured · hook"));
}

#[test]
fn each_unit_is_shown_with_its_name() {
    let shown = [
        Unit::Us,
        Unit::Ms,
        Unit::Bytes,
        Unit::Kb,
        Unit::Cells,
        Unit::PctX100,
        Unit::Count,
    ]
    .map(|u| u.show(205));
    assert_eq!(
        shown,
        [
            "205 us",
            "205 ms",
            "205 B",
            "205 KB",
            "205 cells",
            "2.05%",
            "205"
        ]
    );
}

#[test]
fn the_bench_returns_a_figure_for_every_number_it_prints() {
    let mut out = Vec::new();
    let report = run_bench(3, &mut out).unwrap();
    let of = |scenario: &str, key: &str| {
        report
            .figures
            .iter()
            .find(|f| f.scenario == scenario && f.key == key)
            .unwrap_or_else(|| panic!("no {key} for {scenario}"))
            .value
    };
    assert_eq!(of("basic 272x80", "frames"), 3);
    assert_eq!(of("basic 272x80", "bytes_per_frame"), report.bytes.mean);
    assert_eq!(of("basic 272x80 start-up", "frames"), 30);
    assert_eq!(
        of("basic 272x80 start-up", "bytes_max"),
        report.startup_bytes.max
    );
    assert_eq!(of("json 4MiB", "json_line"), report.json_big_us);
    assert_eq!(of("json 10k lines", "json_lines"), report.json_small_us);
    assert_eq!(of("full 272x80", "frames"), 3);
    let recorded = |profile| measure_profile(STARTUP_FRAMES + 3, profile).split_off(30);
    for (scenario, profile) in [
        ("basic 272x80", Profile::Basic),
        ("full 272x80", Profile::Full),
    ] {
        let cells = recorded(profile).iter().map(|s| s.1).sum();
        let share = share_x100(cells, 3, 272 * 80);
        assert_eq!(of(scenario, "changed_cells"), share);
        let judged = report
            .figures
            .iter()
            .find(|f| f.scenario == scenario && f.key == "changed_cells")
            .unwrap();
        assert_eq!(judged.budget, Some(budget::CHANGED_CELLS_SNOW.key));
    }
    assert!(of("full 272x80 start-up", "cells_max") > 0);
    let text = String::from_utf8(out).unwrap();
    for (cols, rows) in crate::bench::sizes::SIZES {
        let scenario = format!("size {cols}x{rows}");
        let line = text.lines().find(|l| l.starts_with(&scenario)).unwrap();
        for (key, label) in [("scene_us", "scene µs "), ("rss_kb", "rss KB ")] {
            let value = of(&scenario, key);
            assert!(line.contains(&format!("{label}{value}")), "{line}");
        }
        assert!(of(&scenario, "changed_cells") > 0);
        assert!(of(&scenario, "bytes_per_frame") > 0);
        assert!(of(&scenario, "frame_p99") > 0);
    }
}

#[test]
fn at_10_fps_the_bench_paints_twice_the_frames_and_judges_the_periods() {
    let plan = Plan {
        frames: 3,
        schedule: Schedule::Fps10,
    };
    let mut out = Vec::new();
    let report = run_bench_at(plan, &mut out).unwrap();
    assert_eq!(report.frames, 6);
    let text = String::from_utf8(out).unwrap();
    for label in [
        "frames 6 · ",
        "start-up frames 60,",
        "full · frames 6 · ",
        "full · start-up frames 60 · ",
    ] {
        assert!(
            text.lines().any(|l| l.starts_with(label)),
            "{label}: {text}"
        );
    }
    let of = |scenario: &str, key: &str| {
        let found = report
            .figures
            .iter()
            .find(|f| f.scenario == scenario && f.key == key);
        found
            .unwrap_or_else(|| panic!("no {key} for {scenario}"))
            .value
    };
    assert_eq!(of("basic 272x80 start-up", "frames"), 60);
    assert_eq!(of("full 272x80", "frames"), 6);
    // Two frames to a period: its mean is twice the mean frame, but for rounding.
    assert!(of("basic 272x80", "bytes_per_frame").abs_diff(2 * report.bytes.mean) <= 2);
    let mut scenarios = vec!["basic 272x80".to_string(), "full 272x80".to_string()];
    scenarios.extend(crate::bench::sizes::SIZES.map(|(c, r)| format!("size {c}x{r}")));
    for scenario in scenarios {
        assert_eq!(of(&scenario, "frames_per_second"), 10);
        let bytes = of(&scenario, "bytes_per_frame");
        let line = format!("period · {scenario} · bytes {bytes}/");
        assert!(text.lines().any(|l| l.starts_with(&line)), "{line}");
        let line = format!(
            "second · {scenario} · bytes {} ·",
            of(&scenario, "bytes_per_second")
        );
        assert!(text.lines().any(|l| l.starts_with(&line)), "{line}");
    }
}

#[test]
fn the_json_holds_every_figure_with_its_verdict() {
    let figures = [
        Figure::judged(&budget::FRAME_MEAN, "a \"b\"", 1),
        Figure::judged(&budget::CHANGED_CELLS, "c", 1_001),
        Figure::recorded("frames", "c", 7, Unit::Count),
    ];
    let mut out = Vec::new();
    assert!(write_json(&figures, &[], &mut out).unwrap());
    assert_eq!(
        String::from_utf8(out).unwrap(),
        concat!(
            r#"{"figures":[{"key":"frame_mean","scenario":"a \"b\"","value":1,"unit":"us","#,
            r#""limit":"under 3000 us","verdict":"ok"},"#,
            r#"{"key":"changed_cells","scenario":"c","value":1001,"unit":"pct_x100","#,
            r#""limit":"at most 10.00%","verdict":"over"},"#,
            r#"{"key":"frames","scenario":"c","value":7,"unit":"count","#,
            r#""limit":null,"verdict":"recorded"}],"#,
            r#""not_measured":["frame_p99","changed_cells_snow","bytes_per_frame","cpu_mean","#,
            r#""first_frame","hook","json_line","json_lines","footprint_mean","footprint_median","#,
            r#""footprint_p99"]}"#,
            "\n",
        )
    );
    let mut out = Vec::new();
    assert!(!write_json(&figures[..1], &[], &mut out).unwrap());
}

#[test]
fn every_unit_has_its_name_in_the_json() {
    for (unit, name) in [
        (Unit::Us, "us"),
        (Unit::Ms, "ms"),
        (Unit::Bytes, "bytes"),
        (Unit::Kb, "kb"),
        (Unit::Cells, "cells"),
        (Unit::PctX100, "pct_x100"),
        (Unit::Count, "count"),
    ] {
        let mut out = Vec::new();
        write_json(&[Figure::recorded("k", "s", 0, unit)], &[], &mut out).unwrap();
        let json = ccworld_json::parse(&String::from_utf8(out).unwrap()).unwrap();
        let figure = &json.get("figures").unwrap().as_array().unwrap()[0];
        assert_eq!(figure.get("unit").unwrap().as_str(), Some(name));
    }
}
