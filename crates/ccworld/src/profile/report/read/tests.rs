//! Tests for reading one run file: the time each sample stands for, the log's running total
//! turned into what each sample added, and the last summary's p99.

use super::*;
use crate::profile::report::tests::{S, header, summary};
use crate::testutil::TempDir;

fn parsed(lines: &[String]) -> Run {
    parse_run(&lines.join("\n"))
}

#[test]
fn each_sample_stands_for_the_time_since_the_one_before() {
    let run = parsed(&[
        header(1, 500),
        S::at(500).line(),
        S::at(1000).line(),
        S::at(3000).line(),
    ]);
    let dts: Vec<u64> = run.samples.iter().map(|s| s.dt_ms).collect();
    assert_eq!(dts, [500, 500, 2000]);
    assert!(run.samples.iter().all(|s| s.interval_ms == 500));
}

#[test]
fn a_header_names_its_build_and_an_old_one_without_the_field_says_unknown() {
    let named = parsed(&[
        r#"{"kind":"run","format":1,"ccworld":"0.0.0","build":"abc1234-dirty","start_s":1,"interval_ms":1000}"#
            .to_string(),
        S::at(1000).line(),
    ]);
    assert_eq!(named.build, "abc1234-dirty");
    let old = parsed(&[header(1, 1000), S::at(1000).line()]);
    assert_eq!(old.build, "unknown");
    let none = parsed(&[S::at(1000).line()]);
    assert_eq!(none.build, "unknown");
}

#[test]
fn a_run_without_a_header_or_with_a_zero_interval_takes_one_second() {
    let run = parsed(&[S::at(1000).line()]);
    assert_eq!(run.samples[0].interval_ms, 1000);
    let zero = parsed(&[header(1, 0), S::at(1000).line()]);
    assert_eq!(zero.samples[0].interval_ms, 1000);
}

#[test]
fn a_time_that_goes_back_or_is_missing_stands_for_nothing() {
    let missing = r#"{"kind":"sample","frames":1}"#.to_string();
    let run = parsed(&[
        S::at(2000).line(),
        S::at(1000).line(),
        missing,
        S::at(3000).line(),
    ]);
    let dts: Vec<u64> = run.samples.iter().map(|s| s.dt_ms).collect();
    assert_eq!(dts, [2000, 0, 0, 1000]);
}

#[test]
fn the_logs_running_total_becomes_what_each_sample_added() {
    let with_log = |t, log| S {
        log: Some(log),
        ..S::at(t)
    };
    let run = parsed(&[
        with_log(1000, 100).line(),
        S::at(2000).line(),
        with_log(3000, 350).line(),
    ]);
    let added: Vec<u64> = run.samples.iter().map(|s| s.log_busy_us).collect();
    assert_eq!(added, [100, 0, 250]);
}

#[test]
fn every_member_of_a_sample_is_read() {
    let sample = S {
        cpu: Some((250, 2)),
        rss: Some(7),
        frames: 3,
        bytes: 4,
        fmean: 5,
        ships: 6,
        working: 2,
        self_wall: 8,
        est: 9,
        size: Some((272, 80)),
        ..S::at(1000)
    };
    let line = sample
        .line()
        .replace(r#""poll_mean_us":0"#, r#""poll_mean_us":11"#)
        .replace(r#""present_mean_us":0"#, r#""present_mean_us":44"#);
    let got = &parsed(&[line]).samples[0];
    let want = Sample {
        dt_ms: 1000,
        interval_ms: 1000,
        cpu_pct_x100: Some(250),
        cpu_window_s: Some(2),
        rss: Some(7),
        footprint: None,
        footprint_ms: 0,
        footprint_read_ms: 0,
        cpu_read_ms: 2000,
        footprint_call_us: 0,
        frames: 3,
        hidden: false,
        counted: false,
        bytes: 4,
        frame_mean_us: 5,
        phase_mean_us: [11, 0, 0, 44],
        ships: 6,
        working: 2,
        size: Some((272, 80)),
        self_wall_us: 8,
        self_rss_est: 9,
        log_busy_us: 0,
    };
    assert_eq!(got, &want);
}

#[test]
fn the_last_summary_with_frames_gives_the_p99() {
    let run = parsed(&[S::at(1000).line(), summary(5, 100), summary(9, 200)]);
    assert_eq!(run.frame_p99_us, Some(200));
    let none = parsed(&[S::at(1000).line()]);
    assert_eq!(none.frame_p99_us, None);
    let idle = parsed(&[S::at(1000).line(), summary(0, 0)]);
    assert_eq!(idle.frame_p99_us, None);
}

#[test]
fn lines_that_are_not_ours_are_passed_over() {
    let run = parsed(&[
        "not json".to_string(),
        r#"{"kind":"other"}"#.to_string(),
        r#"{"no_kind":1}"#.to_string(),
        S::at(1000).line(),
        r#"{"kind":"sample","t_ms":2"#.to_string(),
    ]);
    assert_eq!(run.samples.len(), 1);
}

#[test]
fn load_reads_a_file_and_gives_nothing_for_a_missing_or_empty_one() {
    let dir = TempDir::new("read-load");
    let path = dir.write(
        "run.jsonl",
        &format!("{}\n{}\n", header(1, 1000), S::at(1000).line()),
    );
    assert_eq!(load(&path).unwrap().samples.len(), 1);
    let empty = dir.write("empty.jsonl", &format!("{}\n", header(1, 1000)));
    assert_eq!(load(&empty), None);
    assert_eq!(load(&dir.path().join("missing.jsonl")), None);
    let binary = dir.path().join("binary.jsonl");
    std::fs::write(&binary, [0xff, 0xfe, 0x0a]).unwrap();
    assert_eq!(load(&binary), None);
}

#[test]
fn a_sample_covers_no_more_time_than_passed_since_the_one_before() {
    // The last is what a run that quit 300 ms after a sample writes; the one at the same
    // time as its predecessor has no time of its own to take.
    let run = parsed(&[
        header(1, 1000),
        S::at(1000).line(),
        S::at(3000).line(),
        S::at(3000).line(),
        S::at(3300).line(),
    ]);
    let covered: Vec<u64> = run.samples.iter().map(|s| s.interval_ms).collect();
    assert_eq!(covered, [1000, 1000, 1000, 300]);
}

#[test]
fn a_footprint_stands_for_the_time_since_the_one_before_it() {
    let line = |t_ms: u64, footprint: Option<u64>, calls: u64| {
        let held = footprint.map_or_else(String::new, |f| format!(r#","footprint":{f}"#));
        format!(r#"{{"kind":"sample","t_ms":{t_ms}{held},"self_footprint_wall_total_us":{calls}}}"#)
    };
    let run = parsed(&[
        line(1000, Some(5), 40),
        line(2000, None, 40),
        line(12_000, Some(6), 100),
    ]);
    let got: Vec<(Option<u64>, u64, u64)> = run
        .samples
        .iter()
        .map(|s| (s.footprint, s.footprint_ms, s.footprint_call_us))
        .collect();
    assert_eq!(
        got,
        [(Some(5), 1000, 40), (None, 0, 0), (Some(6), 11_000, 60)]
    );
}

#[test]
fn a_sample_is_hidden_when_more_ticks_drew_nothing_than_frames_were_drawn() {
    let with = |frames, hidden| S {
        frames,
        hidden,
        ..S::at(1000)
    };
    let run = parsed(&[
        header(1, 1000),
        with(0, Some(5)).line(),
        with(2, Some(3)).line(),
        with(2, Some(2)).line(),
        with(5, Some(0)).line(),
        with(5, None).line(),
        with(0, None).line(),
    ]);
    let hidden: Vec<bool> = run.samples.iter().map(|s| s.hidden).collect();
    assert_eq!(hidden, [true, true, false, false, false, false]);
}
