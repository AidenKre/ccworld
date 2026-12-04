//! Tests for the benchmark frame: statistics, the synthetic inputs and the report line.

use std::collections::BTreeSet;

use super::*;
use crate::world::motion::STARTUP_SAIL_MAX_MS;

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
    assert_eq!(text.lines().count(), 2);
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

#[test]
fn ticks_advance_by_the_step() {
    assert_eq!(tick_times(0), (0, NOW_MS));
    assert_eq!(tick_times(3), (600, NOW_MS + 600));
}

#[test]
fn measure_returns_one_sample_per_frame() {
    assert_eq!(measure(0).len(), 0);
    assert_eq!(measure(2).len(), 2);
}

#[test]
fn time_us_measures_elapsed_microseconds() {
    let us = time_us(|| std::thread::sleep(std::time::Duration::from_millis(5)));
    assert!((5_000..5_000_000).contains(&us), "{us}");
}

#[test]
fn stats_rounds_mean_down_and_ranks_up() {
    let one = stats(&mut [7]);
    assert_eq!((one.mean, one.p95, one.p99, one.max), (7, 7, 7, 7));
    assert_eq!(stats(&mut [1, 2]).mean, 1);
    let mut v: Vec<u64> = (1..=20).collect();
    let s = stats(&mut v);
    assert_eq!((s.p95, s.p99), (19, 20));
}

#[test]
fn fleet_sessions_carry_their_fields() {
    let now = NOW_MS;
    let fleet = synthetic_fleet(now);
    assert_eq!((fleet.total, fleet.hidden_anchored), (12, 0));
    for (i, s) in fleet.ships.iter().enumerate() {
        let n = u32::try_from(i).unwrap_or(0);
        assert_eq!(s.pid, 1000 + n);
        assert_eq!(s.id, format!("bench-session-{i:02}"));
        assert_eq!(s.tokens_per_sec, 40 + n);
        assert_eq!(s.subagents, u32::from(n % 3 == 0));
        assert_eq!(s.turn_started_ms, Some(now - 20_000));
    }
    let blocked = Activity::Blocked {
        reason: BlockReason::Permission {
            tool: "Bash".to_string(),
        },
        since_ms: now - 30_000,
    };
    assert_eq!(fleet.ships[4].activity, blocked);
    assert_eq!(
        fleet.ships[6].activity,
        Activity::Done {
            since_ms: now - 60_000
        }
    );
    let error = Activity::Error {
        message: "request failed".to_string(),
        since_ms: now - 90_000,
    };
    assert_eq!(fleet.ships[8].activity, error);
    let anchored = Activity::Anchored {
        since_ms: now - 600_000,
    };
    assert_eq!(fleet.ships[9].activity, anchored);
}

#[test]
fn big_line_stops_within_one_chunk_of_4_mib() {
    let line = big_json_line();
    assert!(line.len() < 4 * 1024 * 1024 + 100);
    assert!(line.ends_with("\"}"));
}

#[test]
fn small_lines_are_exactly_320_bytes() {
    assert!(small_json_lines().iter().all(|l| l.len() == 320));
}

#[test]
fn report_line_carries_the_report_numbers() {
    let mut out = Vec::new();
    let r = run_bench(3, &mut out).unwrap_or_default();
    let text = String::from_utf8_lossy(&out).into_owned();
    let want = format!(
        "frames 3 · frame µs {}/{} · changed cells {}/{} · bytes {}/{}/{} · json 4MiB µs {} · json 10k µs {}\n",
        r.frame_us.mean,
        r.frame_us.p99,
        r.changed_cells.mean,
        r.changed_cells.p95,
        r.bytes.mean,
        r.bytes.p95,
        r.bytes.max,
        r.json_big_us,
        r.json_small_us
    );
    assert_eq!(text.lines().next(), Some(want.trim_end()), "{text}");
    assert!(r.changed_cells.max > 0 && r.bytes.mean <= r.bytes.max);
    assert!(r.frame_us.mean <= r.frame_us.max);
}

#[test]
fn the_start_up_frames_last_past_the_fleet_sailing_in() {
    let routed_ms = 4 * STEP_MS;
    assert!(u64::from(STARTUP_FRAMES) * STEP_MS >= STARTUP_SAIL_MAX_MS + routed_ms);
}

#[test]
fn the_recorded_frames_follow_the_start_up_frames_on_a_line_of_their_own() {
    let mut out = Vec::new();
    let r = run_bench(3, &mut out).unwrap_or_default();
    let text = String::from_utf8_lossy(&out).into_owned();
    let all = measure(STARTUP_FRAMES + 3);
    let series =
        |s: &[Sample], pick: fn(&Sample) -> u64| stats(&mut s.iter().map(pick).collect::<Vec<_>>());
    let (start, recorded) = all.split_at(STARTUP_FRAMES as usize);
    assert_eq!(r.changed_cells, series(recorded, |s| s.1));
    assert_eq!(r.bytes, series(recorded, |s| s.2));
    assert_eq!(r.startup_cells, series(start, |s| s.1));
    assert_eq!(r.startup_bytes, series(start, |s| s.2));
    assert!(r.startup_bytes.max > r.bytes.max, "{r:?}");
    let line = text.lines().nth(1).unwrap_or_default();
    let want = format!(
        "start-up frames {STARTUP_FRAMES}, not in the line above · frame µs {}/{} · changed cells {}/{} · bytes {}/{}",
        r.startup_frame_us.mean,
        r.startup_frame_us.max,
        r.startup_cells.mean,
        r.startup_cells.max,
        r.startup_bytes.mean,
        r.startup_bytes.max,
    );
    assert_eq!(line, want);
    assert!(r.startup_frame_us.max > 0);
}
