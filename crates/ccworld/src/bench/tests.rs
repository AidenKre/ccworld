//! Tests for the benchmark frame: statistics, the synthetic inputs and the report line.

use std::collections::BTreeSet;

use super::*;

#[test]
fn stats_small_set() {
    let s = stats(&mut [5, 1, 4, 2, 3]);
    assert_eq!(
        s,
        Stats {
            mean: 3,
            p95: 5,
            p99: 5,
            max: 5
        }
    );
}

#[test]
fn stats_hundred_values() {
    let mut v: Vec<u64> = (1..=100).collect();
    let s = stats(&mut v);
    assert_eq!((s.mean, s.p95, s.p99, s.max), (50, 95, 99, 100));
}

#[test]
fn stats_empty_is_zero() {
    assert_eq!(stats(&mut []), Stats::default());
}

#[test]
fn fleet_has_the_stated_mix_and_unique_ids() {
    let fleet = synthetic_fleet(NOW_MS);
    let count = |f: fn(&Activity) -> bool| fleet.ships.iter().filter(|s| f(&s.activity)).count();
    assert_eq!(fleet.ships.len(), 12);
    assert_eq!(count(|a| matches!(a, Activity::Working)), 4);
    assert_eq!(count(|a| matches!(a, Activity::Blocked { .. })), 2);
    assert_eq!(count(|a| matches!(a, Activity::Done { .. })), 2);
    assert_eq!(count(|a| matches!(a, Activity::Error { .. })), 1);
    assert_eq!(count(|a| matches!(a, Activity::Anchored { .. })), 3);
    let ids: BTreeSet<_> = fleet.ships.iter().map(|s| s.id.clone()).collect();
    let pids: BTreeSet<_> = fleet.ships.iter().map(|s| s.pid).collect();
    assert_eq!((ids.len(), pids.len()), (12, 12));
}

#[test]
fn big_line_parses_and_is_the_right_size() {
    let line = big_json_line();
    assert!(line.len() >= 4 * 1024 * 1024);
    assert!(line.len() <= 4_500_000 + 1024 * 1024 / 2);
    assert!(ccworld_json::parse(&line).is_ok());
}

#[test]
fn small_lines_parse_and_are_about_320_bytes() {
    let lines = small_json_lines();
    assert_eq!(lines.len(), 10_000);
    assert!(lines.iter().all(|l| ccworld_json::parse(l).is_ok()));
    assert!(lines.iter().all(|l| (300..=360).contains(&l.len())));
}

#[test]
fn later_frames_write_fewer_bytes_than_the_first() {
    let samples = measure(4);
    assert_eq!(samples.len(), 4);
    assert!(samples[0].2 > 0 && samples[0].1 > 0);
    assert!(samples[1..].iter().all(|s| s.2 < samples[0].2));
}

#[test]
fn run_bench_writes_one_labelled_line() {
    let mut out = Vec::new();
    let report = run_bench(3, &mut out).unwrap_or_default();
    assert_eq!(report.frames, 3);
    let text = String::from_utf8_lossy(&out);
    assert_eq!(text.lines().count(), 1);
    for label in [
        "frames 3",
        "frame µs",
        "changed cells",
        "bytes",
        "json 4MiB µs",
        "json 10k µs",
    ] {
        assert!(text.contains(label), "missing {label}");
    }
    assert!(report.bytes.max > 0);
}
