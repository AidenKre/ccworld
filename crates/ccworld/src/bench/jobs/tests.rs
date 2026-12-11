//! Tests for the report of the job times, over made-up numbers.

use super::*;
use crate::app::marks::{Job, Tally};

fn times() -> Times {
    let mut times = Times {
        ticks_us: vec![1_000, 2_000, 3_000, 20_000],
        ..Times::default()
    };
    times.jobs[Job::Events as usize] = Tally {
        sum_us: 8_000,
        max_us: 5_000,
        ran: 3,
    };
    times
}

#[test]
fn the_table_gives_each_job_its_mean_over_all_ticks_and_its_share() {
    let mut out = Vec::new();
    write(&times(), &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    // 8 ms of the 800 ms the four ticks cover is 1%.
    assert!(
        text.contains("\nevents · 2000 · 5000 · 3 · 1.000\n"),
        "{text}"
    );
    assert!(text.contains("\nkeeper · 0 · 0 · 0 · 0.000\n"), "{text}");
    assert!(text.ends_with("tick: 4 ticks · mean 6500 us · p99 20000 us\n"));
    assert_eq!(text.lines().count(), JOBS.len() + 2);
}

#[test]
fn the_whole_tick_is_judged_and_the_jobs_are_recorded() {
    let got = figures(&times(), "live");
    assert_eq!(got.len(), JOBS.len() * 3 + 2);
    let of = |key: &str, scenario: &str| {
        got.iter()
            .find(|f| f.key == key && f.scenario == scenario)
            .map(|f| (f.value, f.budget))
            .unwrap()
    };
    assert_eq!(of("job_mean", "live: events"), (2_000, None));
    assert_eq!(of("job_max", "live: events"), (5_000, None));
    assert_eq!(of("job_ticks", "live: events"), (3, None));
    assert_eq!(of("tick_mean", "live"), (6_500, Some("frame_mean")));
    assert_eq!(of("tick_p99", "live"), (20_000, Some("frame_p99")));
}
