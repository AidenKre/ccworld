//! Tests for the summary line and the sampler's own cost: what a small fixed run adds up to,
//! what the sampler spent, and what is left of the process's CPU once that is taken out.

use super::*;

#[test]
fn an_empty_run_has_a_summary_of_zeros_and_no_cpu_figures() {
    let mut rig = rig(Options::default());
    rig.sampler.finish();
    let s = &rig.of_kind("summary")[0];
    for name in [
        "samples",
        "frames",
        "frame_mean_us",
        "frame_p99_us",
        "frame_max_us",
        "bytes",
        "bytes_per_frame",
        "cells",
        "readings",
        "poll_mean_us",
        "present_max_us",
    ] {
        assert_eq!(num(s, name), Some(0), "{name}");
    }
    for name in [
        "rss_mean",
        "rss_peak",
        "cpu_us",
        "span_us",
        "cpu_mean_pct_x100",
        "log_busy_us",
    ] {
        assert_eq!(num(s, name), None, "{name}");
    }
    assert!(num(s, "self_rss_est").unwrap() > 0);
}

#[test]
fn the_summary_adds_up_the_frames_the_cpu_and_the_memory_of_a_small_fixed_run() {
    // Nineteen CPU readings between twenty samples: eighteen of 0.10% and one of 0.95%.
    let mut cpu = 0;
    let readings = (0..20)
        .map(|i| {
            cpu += if i == 19 { 9_500 } else { 1_000 };
            Some(reading(cpu, 1_000 * (i + 1)))
        })
        .collect();
    let mut rig = rig(Options {
        readings,
        ..Options::default()
    });
    // A hundred frames of 1 to 100 microseconds in one phase, five to a second.
    for second in 0..20 {
        for k in 1..=5 {
            let us = second * 5 + k;
            frame(&rig, [us, 0, 0, 0], 400, 3);
        }
        rig.step_at(second);
    }
    rig.sampler.finish();
    let s = &rig.of_kind("summary")[0];
    assert_eq!(num(s, "samples"), Some(20));
    assert_eq!(num(s, "frames"), Some(100));
    assert_eq!(num(s, "frame_mean_us"), Some(50));
    assert_eq!(num(s, "frame_p99_us"), Some(100));
    assert_eq!(num(s, "frame_max_us"), Some(100));
    assert_eq!(
        (num(s, "poll_mean_us"), num(s, "poll_max_us")),
        (Some(50), Some(100))
    );
    assert_eq!(num(s, "bytes"), Some(40_000));
    assert_eq!(num(s, "bytes_per_frame"), Some(400));
    assert_eq!(num(s, "cells"), Some(300));
    assert_eq!(num(s, "readings"), Some(20));
    assert_eq!(num(s, "rss_peak"), Some(20_000));
    assert_eq!(num(s, "rss_mean"), Some(10_500));
    assert_eq!(num(s, "span_us"), Some(19 * SECOND));
    assert_eq!(num(s, "cpu_us"), Some(18_000 + 9_500));
    assert_eq!(num(s, "cpu_mean_pct_x100"), Some(14));
    assert_eq!(num(s, "cpu_p95_pct_x100"), Some(95));
    assert_eq!(num(s, "cpu_max_pct_x100"), Some(95));
    assert_eq!(num(s, "cpu_window_s"), Some(1));
}

#[test]
fn the_summary_says_how_long_a_window_its_cpu_percentiles_are_averaged_over() {
    let readings = (0..3).map(|i| Some(reading(i * 100_000, 9))).collect();
    let mut rig = rig(Options {
        readings,
        every: 5,
        spawns: true,
        ..Options::default()
    });
    for second in 0..11 {
        rig.step_at(second);
    }
    rig.sampler.finish();
    let s = &rig.of_kind("summary")[0];
    // 100 ms of CPU in the five seconds between two readings is 2.00%, and nothing finer is
    // known: the window is the five seconds, not the one the samples are a second apart.
    assert_eq!(num(s, "cpu_window_s"), Some(5));
    assert_eq!(num(s, "cpu_p95_pct_x100"), Some(200));
    assert_eq!(num(s, "cpu_max_pct_x100"), Some(200));
}

#[test]
fn every_line_carries_the_sampler_own_cost_and_the_totals_add_up() {
    let mut rig = rig(Options::default());
    for second in 1..=5 {
        rig.step_at(second);
    }
    let samples = rig.of_kind("sample");
    let costs = all(&samples, "self_wall_us");
    let totals = all(&samples, "self_wall_total_us");
    assert_eq!(costs.len(), 5);
    // Counters and reading, two clock calls apart; the first cycle has no earlier write.
    assert_eq!(costs[0], 2 * COST);
    assert!(costs[1] > costs[0], "{costs:?}");
    let mut running = 0;
    for (cost, total) in costs.iter().zip(&totals) {
        running += cost;
        assert_eq!(*total, running);
    }
    rig.sampler.finish();
    let summary = &rig.of_kind("summary")[0];
    let pending = num(summary, "self_wall_us").unwrap() - running;
    assert!(
        pending > 0,
        "the last cycle's writing is counted in the final summary"
    );
    assert_eq!(num(summary, "self_ps_wall_us"), Some(0));
    assert!(all(&samples, "self_rss_est").iter().all(|b| *b > 4_000));
}

#[test]
fn the_time_a_ps_child_takes_is_counted_apart_and_is_not_the_processs_own() {
    let readings = (0..3).map(|i| Some(reading(i * 1_000, 5))).collect();
    let mut rig = rig(Options {
        readings,
        every: 1,
        spawns: true,
        ..Options::default()
    });
    for second in 1..=3 {
        rig.step_at(second);
    }
    let samples = rig.of_kind("sample");
    let ps = all(&samples, "self_ps_wall_total_us");
    assert_eq!(ps, [COST, 2 * COST, 3 * COST]);
    let totals = all(&samples, "self_wall_total_us");
    assert!(totals[0] > ps[0]);
}

#[test]
fn without_the_profiler_and_the_log_the_summary_gives_the_net_cpu_of_the_process() {
    let log = Arc::new(AtomicU64::new(0));
    let readings = (0..10).map(|i| Some(reading(i * 30_000, 7))).collect();
    let mut rig = rig(Options {
        readings,
        spawns: true,
        every: 1,
        log_ns: Some(Arc::clone(&log)),
        ..Options::default()
    });
    for second in 0..10 {
        log.store(second * 4_000_000, Ordering::SeqCst);
        rig.step_at(second);
    }
    rig.sampler.finish();
    let samples = rig.of_kind("sample");
    let s = &rig.of_kind("summary")[0];

    let span = num(s, "span_us").unwrap();
    let cpu = num(s, "cpu_us").unwrap();
    assert_eq!((span, cpu), (9 * SECOND, 9 * 30_000));
    assert_eq!(num(s, "cpu_mean_pct_x100"), Some(300));

    // The profiler's in-process time over the span, from the sample lines' running totals.
    let own = |name: &str| all(&samples, name);
    let (total, ps) = (own("self_wall_total_us"), own("self_ps_wall_total_us"));
    let n = total.len() - 1;
    let self_in = (total[n] - ps[n]) - (total[0] - ps[0]);
    assert_eq!(num(s, "span_self_wall_us"), Some(self_in));
    assert_eq!(num(s, "span_ps_wall_us"), Some(ps[n] - ps[0]));
    // The log's busy time went up 4 ms of its nanosecond count each second.
    let log_span = own("log_busy_us")[n] - own("log_busy_us")[0];
    assert_eq!(log_span, 9 * 4_000);
    assert_eq!(num(s, "span_log_us"), Some(log_span));
    assert!(self_in > 0);

    let net = cpu - self_in - log_span;
    assert_eq!(num(s, "cpu_net_pct_x100"), Some(net * 10_000 / span));
    assert!(num(s, "cpu_net_pct_x100") < num(s, "cpu_mean_pct_x100"));
    assert_eq!(
        num(s, "self_wall_pct_x100"),
        Some((self_in + (ps[n] - ps[0])) * 10_000 / span)
    );
    assert_eq!(num(s, "log_busy_us"), Some(own("log_busy_us")[n]));
}

#[test]
fn a_net_figure_never_goes_below_zero() {
    let log = Arc::new(AtomicU64::new(0));
    let readings = (0..4).map(|i| Some(reading(i * 10, 7))).collect();
    let mut rig = rig(Options {
        readings,
        log_ns: Some(Arc::clone(&log)),
        ..Options::default()
    });
    for second in 0..4 {
        log.store(second * 900_000_000, Ordering::SeqCst);
        rig.step_at(second);
    }
    rig.sampler.finish();
    let s = &rig.of_kind("summary")[0];
    assert_eq!(num(s, "cpu_net_pct_x100"), Some(0));
}

#[test]
fn no_line_names_a_path_or_holds_text_other_than_the_words_fixed_in_the_program() {
    let mut rig = rig(Options {
        readings: vec![Some(reading(1, 1))],
        ..Options::default()
    });
    frame(&rig, [1, 2, 3, 4], 5, 6);
    rig.step_at(1);
    rig.sampler.finish();
    let text = read_text(rig.sampler.path());
    let dir = rig.dir.path().to_string_lossy().into_owned();
    assert!(!text.contains(&dir), "{text}");
    assert!(!text.contains('/'), "{text}");
    for line in text.lines() {
        let value = parse(line).unwrap();
        for (_, v) in value.as_object().unwrap() {
            let is_text = v.as_str().is_some();
            let ok = !is_text
                || [
                    "run",
                    "sample",
                    "summary",
                    "proc",
                    "quit",
                    "panic",
                    env!("CARGO_PKG_VERSION"),
                    crate::build::BUILD,
                ]
                .contains(&v.as_str().unwrap());
            assert!(ok, "{line}");
        }
    }
}

#[test]
fn frames_drawn_after_the_last_sample_are_in_a_last_sample_and_in_the_final_summary() {
    let mut rig = rig(Options::default());
    frame(&rig, [10, 0, 0, 0], 400, 3);
    rig.step_at(1);
    frame(&rig, [20, 0, 0, 0], 500, 4);
    frame(&rig, [30, 0, 0, 0], 600, 5);
    rig.now.store(SECOND + SECOND / 2, Ordering::SeqCst);
    rig.sampler.finish();

    let lines = rig.lines();
    let kinds: Vec<&str> = lines
        .iter()
        .filter_map(|l| l.get("kind").and_then(Value::as_str))
        .collect();
    assert_eq!(kinds, ["run", "sample", "sample", "summary"]);
    let (last, summary) = (&lines[2], &lines[3]);
    assert_eq!(num(last, "t_ms"), Some(1_500));
    assert_eq!(num(last, "frames"), Some(2));
    assert_eq!(num(last, "bytes"), Some(1_100));
    assert_eq!(num(last, "frame_max_us"), Some(30));
    assert_eq!(num(last, "rss"), None);
    assert_eq!(num(summary, "samples"), Some(2));
    assert_eq!(num(summary, "frames"), Some(3));
    assert_eq!(num(summary, "bytes"), Some(1_500));
    assert_eq!(num(summary, "cells"), Some(12));
    assert_eq!(num(summary, "frame_max_us"), Some(30));
    // The last sample's cost is in the running total, and the summary has nothing more.
    let samples = rig.of_kind("sample");
    let cost: u64 = all(&samples, "self_wall_us").iter().sum();
    assert_eq!(num(last, "self_wall_total_us"), Some(cost));
    assert_eq!(num(summary, "self_wall_us"), Some(cost));
}

#[test]
fn a_run_that_drew_nothing_since_its_last_sample_ends_without_another() {
    let mut rig = rig(Options::default());
    frame(&rig, [10, 0, 0, 0], 400, 3);
    rig.step_at(1);
    rig.sampler.finish();
    assert_eq!(rig.of_kind("sample").len(), 1);
    assert_eq!(num(&rig.of_kind("summary")[0], "samples"), Some(1));
}
