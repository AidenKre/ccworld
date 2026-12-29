//! Tests for drawing a report: the words of the text form and every member of the JSON one.

use super::*;
use crate::profile::report::figures::Stats;
use crate::profile::report::sizes::Sizes;
use crate::profile::report::{RunBuild, Writes};
use ccworld_json::{Value, parse};

fn stats(time_ms: u64) -> Stats {
    Stats {
        time_ms,
        cpu_read_ms: time_ms,
        footprint_read_ms: time_ms,
        cpu_mean: Some(150),
        cpu_mean_wo: Some(125),
        cpu_own: Some(25),
        cpu_p95: Some(300),
        cpu_p95_wo: Some(280),
        cpu_max: Some(450),
        cpu_max_wo: Some(430),
        rss_mean: Some(26_500_000),
        rss_mean_wo: Some(26_400_000),
        rss_own: Some(100_000),
        rss_peak: Some(31_250_000),
        rss_peak_wo: Some(31_150_000),
        frame_mean_us: Some(600),
        bytes_per_frame: Some(39_000),
        bytes_per_s: Some(120_000),
        phase_share: [Some(500), Some(250), Some(4000), Some(5250)],
        footprint_mean: Some(11_250_000),
        footprint_median: Some(11_000_000),
        footprint_p99: Some(20_500_000),
        footprint_calls: Some(8),
    }
}

fn report() -> Report {
    Report {
        runs: 3,
        skipped: 1,
        all: stats(3_725_000),
        from_totals: 0,
        buckets: [stats(1000), stats(2000), Stats::default(), stats(4000)],
        states: [stats(5000), stats(6000)],
        visibility: [stats(3_000_000), stats(725_000)],
        drawn: stats(3_000_000),
        undated_ms: 0,
        frame_p99_us: Some(16_000),
        writes: Writes::default(),
        sizes: Sizes::default(),
        run_builds: Vec::new(),
    }
}

/// The text with each line's runs of blanks made one, so that columns do not matter.
fn lines(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

#[test]
fn the_text_gives_the_runs_the_time_and_each_figure_with_its_verdict() {
    let text = text(&report());
    let got = lines(&text);
    assert_eq!(
        got[0],
        "ccworld profile report: 3 runs, 1 skipped for having no samples, 1h 02m 05s covered"
    );
    assert_eq!(got[2], "figure measured without profiler budget verdict");
    assert_eq!(got[3], "CPU mean 1.50% 1.25% < 2.00% met");
    assert_eq!(got[4], "CPU p95 of windows 3.00% 2.80% - -");
    assert_eq!(
        got[6],
        "CPU of profiler and debug log (estimate) 0.25% - - -"
    );
    assert_eq!(got[7], "RSS mean 26.50 MB 26.40 MB - -");
    assert_eq!(got[8], "RSS peak 31.25 MB 31.15 MB - -");
    assert_eq!(got[10], "Footprint mean 11.25 MB - < 15.00 MB met");
    assert_eq!(got[11], "Footprint median 11.00 MB - < 15.00 MB met");
    assert_eq!(got[12], "Footprint p99 20.50 MB - < 20.00 MB over");
    assert_eq!(got[13], "Footprint calls, wall time 0.08% - - -");
    assert_eq!(got[14], "Frame time mean 600 us - < 3000 us met");
    assert_eq!(got[15], "Frame time p99 16000 us - <= 15000 us over");
    assert_eq!(got[16], "Bytes per frame 39000 B - < 100000 B met");
    assert_eq!(got[17], "Bytes per second 120000 B/s - - -");
    assert!(text.contains("decision 0117"), "{text}");
    assert!(text.contains("are estimates"), "{text}");
    assert!(text.contains("decision 0053"), "{text}");
}

#[test]
fn the_text_has_a_table_by_ships_one_by_activity_and_the_phase_shares() {
    let got = lines(&text(&report()));
    let at = |title: &str| got.iter().position(|l| l.starts_with(title)).unwrap();
    let ships = at("By ships on the map");
    assert_eq!(
        got[ships + 1],
        "time CPU mean RSS mean frame mean per frame per second"
    );
    assert_eq!(
        got[ships + 2],
        "0 ships 0h 00m 01s 1.25% 26.40 MB 600 us 39000 B 120000 B/s"
    );
    assert_eq!(got[ships + 4], "4-8 ships 0h 00m 00s - - - - -");
    assert_eq!(got[ships + 5].split(' ').next(), Some("9+"));
    let activity = at("By what the ships are doing");
    assert!(got[activity + 2].starts_with("idle 0h 00m 05s"), "{got:?}");
    assert!(
        got[activity + 3].starts_with("busy (a ship working) 0h 00m 06s"),
        "{got:?}"
    );
    let share = at("Share of frame time");
    assert_eq!(
        &got[share + 1..share + 5],
        [
            "poll 5.00%",
            "notify 2.50%",
            "compose 40.00%",
            "present 52.50%"
        ]
    );
}

#[test]
fn one_run_is_not_plural() {
    let mut r = report();
    r.runs = 1;
    r.skipped = 0;
    assert!(text(&r).starts_with("ccworld profile report: 1 run, "));
}

#[test]
fn a_duration_is_in_hours_minutes_and_seconds() {
    assert_eq!(duration(0), "0h 00m 00s");
    assert_eq!(duration(59_999), "0h 00m 59s");
    assert_eq!(duration(3_661_000), "1h 01m 01s");
    assert_eq!(duration(100 * 3_600_000), "100h 00m 00s");
}

#[test]
fn a_figure_with_nothing_to_show_is_a_dash() {
    assert_eq!(show(Unit::Us, None), "-");
    assert_eq!(show(Unit::PctX100, Some(5)), "0.05%");
    assert_eq!(show(Unit::Bytes, Some(1_999_999)), "1.99 MB");
}

#[test]
fn the_json_is_one_line_with_the_same_rows() {
    let line = json(&report());
    assert!(!line.contains('\n'));
    let v = parse(&line).unwrap();
    let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_u64);
    assert_eq!(
        (num(&v, "runs"), num(&v, "skipped"), num(&v, "time_ms")),
        (Some(3), Some(1), Some(3_725_000))
    );
    assert!(
        v.get("estimate_note")
            .and_then(Value::as_str)
            .unwrap()
            .contains("0053")
    );
    let figures = v.get("figures").and_then(Value::as_array).unwrap();
    assert_eq!(figures.len(), 15);
    let cpu = &figures[0];
    assert_eq!(cpu.get("name").and_then(Value::as_str), Some("cpu_mean"));
    assert_eq!(cpu.get("unit").and_then(Value::as_str), Some("pct_x100"));
    assert_eq!(num(cpu, "measured"), Some(150));
    assert_eq!(num(cpu, "without_profiler"), Some(125));
    assert_eq!(num(cpu, "budget"), Some(200));
    assert_eq!(cpu.get("verdict").and_then(Value::as_str), Some("met"));
    let p99 = &figures[12];
    assert_eq!(p99.get("verdict").and_then(Value::as_str), Some("over"));
    assert_eq!(p99.get("without_profiler"), Some(&Value::Null));
    let by_ships = v.get("by_ships").and_then(Value::as_array).unwrap();
    assert_eq!(by_ships.len(), 4);
    assert_eq!(
        by_ships[3].get("name").and_then(Value::as_str),
        Some("9+ ships")
    );
    let group = &by_ships[0];
    let want = [
        ("time_ms", 1000),
        ("cpu_mean_pct_x100", 125),
        ("rss_mean_bytes", 26_400_000),
        ("frame_mean_us", 600),
        ("bytes_per_frame", 39_000),
        ("bytes_per_s", 120_000),
    ];
    for (k, n) in want {
        assert_eq!(num(group, k), Some(n), "{k}");
    }
    assert_eq!(by_ships[2].get("cpu_mean_pct_x100"), Some(&Value::Null));
    let by_activity = v.get("by_activity").and_then(Value::as_array).unwrap();
    assert_eq!(num(&by_activity[1], "time_ms"), Some(6000));
    let phases = v.get("phases").and_then(Value::as_array).unwrap();
    assert_eq!(
        phases[3].get("name").and_then(Value::as_str),
        Some("present")
    );
    assert_eq!(num(&phases[3], "share_pct_x100"), Some(5250));
}

#[test]
fn the_json_names_each_run_file_and_its_build_in_order() {
    let mut report = report();
    report.run_builds = vec![
        RunBuild {
            file: "run-0000000100.jsonl".to_string(),
            build: "abc1234-dirty".to_string(),
        },
        RunBuild {
            file: "run-0000000200.jsonl".to_string(),
            build: "unknown".to_string(),
        },
    ];
    let v = parse(&json(&report)).unwrap();
    let runs = v.get("run_builds").and_then(Value::as_array).unwrap();
    let got: Vec<(&str, &str)> = runs
        .iter()
        .map(|r| {
            let text = |k: &str| r.get(k).and_then(Value::as_str).unwrap();
            (text("file"), text("build"))
        })
        .collect();
    assert_eq!(
        got,
        [
            ("run-0000000100.jsonl", "abc1234-dirty"),
            ("run-0000000200.jsonl", "unknown"),
        ]
    );
}

#[test]
fn a_string_is_quoted_and_escaped_so_that_it_reads_back_the_same() {
    let text = "a\"b\\c\nd\u{1b}e é";
    assert_eq!(string(text), r#""a\"b\\c\u000ad\u001be é""#);
    assert_eq!(parse(&string(text)).unwrap().as_str(), Some(text));
}

#[test]
fn a_number_is_digits_and_nothing_is_null() {
    assert_eq!(number(Some(u64::MAX)), "18446744073709551615");
    assert_eq!(number(None), "null");
}

#[test]
fn an_object_and_an_array_are_compact_and_ordered() {
    assert_eq!(object(&[]), "{}");
    assert_eq!(
        object(&[("a\"", number(Some(1))), ("b", array([string("x")]))]),
        r#"{"a\"":1,"b":["x"]}"#
    );
    assert_eq!(array(Vec::new()), "[]");
    assert_eq!(array([number(None), number(Some(2))]), "[null,2]");
}

#[test]
fn a_report_with_nothing_hidden_says_so_in_one_line_and_has_no_split() {
    let mut r = report();
    r.visibility = [stats(3_725_000), Stats::default()];
    let text = text(&r);
    assert!(
        text.contains("\n0 s hidden: the picture was drawn the whole 1h 02m 05s covered.\n"),
        "{text}"
    );
    assert!(!text.contains("By whether the picture was drawn"), "{text}");
}

#[test]
fn the_json_gives_the_hidden_time_and_the_figures_for_drawn_and_hidden() {
    let v = parse(&json(&report())).unwrap();
    let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_u64);
    assert_eq!(num(&v, "hidden_ms"), Some(725_000));
    let split = v.get("by_visibility").and_then(Value::as_array).unwrap();
    assert_eq!(split.len(), 2);
    assert_eq!(
        split[1].get("name").and_then(Value::as_str),
        Some("hidden (nothing composed or drawn)")
    );
    let want = [
        ("time_ms", 3_000_000),
        ("cpu_mean_pct_x100", 125),
        ("cpu_p95_pct_x100", 280),
        ("rss_mean_bytes", 26_400_000),
        ("footprint_mean_bytes", 11_250_000),
        ("footprint_median_bytes", 11_000_000),
        ("footprint_p99_bytes", 20_500_000),
        ("frame_mean_us", 600),
        ("bytes_per_frame", 39_000),
        ("bytes_per_s", 120_000),
    ];
    for (k, n) in want {
        assert_eq!(num(&split[0], k), Some(n), "{k}");
    }
    let hidden = &split[1];
    for (k, n) in [
        ("time_ms", 725_000),
        ("cpu_mean_pct_x100", 125),
        ("cpu_p95_pct_x100", 280),
        ("rss_mean_bytes", 26_400_000),
        ("footprint_mean_bytes", 11_250_000),
        ("footprint_median_bytes", 11_000_000),
        ("footprint_p99_bytes", 20_500_000),
        ("frame_mean_us", 600),
        ("bytes_per_frame", 39_000),
        ("bytes_per_s", 120_000),
    ] {
        assert_eq!(num(hidden, k), Some(n), "{k}");
    }
    let mut none = report();
    none.visibility[1] = Stats {
        time_ms: 5000,
        ..Stats::default()
    };
    let v = parse(&json(&none)).unwrap();
    let hidden = &v.get("by_visibility").and_then(Value::as_array).unwrap()[1];
    assert_eq!(num(hidden, "time_ms"), Some(5000));
    for k in [
        "cpu_mean_pct_x100",
        "footprint_p99_bytes",
        "frame_mean_us",
        "bytes_per_frame",
    ] {
        assert_eq!(hidden.get(k), Some(&Value::Null), "{k}");
    }
}

#[test]
fn notes_are_broken_at_spaces_into_lines_no_longer_than_the_width() {
    assert_eq!(wrap("aaa bbb ccc", 7), "aaa bbb\nccc\n");
    assert_eq!(wrap("aaa bbb ccc", 6), "aaa\nbbb\nccc\n");
    assert_eq!(wrap("aaa bbb ccc", 11), "aaa bbb ccc\n");
    assert_eq!(wrap("a  toolongword b", 5), "a\ntoolongword\nb\n");
    assert_eq!(wrap("", 5), "\n");
}
