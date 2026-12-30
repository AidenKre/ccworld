//! Tests for adding samples up: weighting by the time a sample stands for, taking the
//! profiler's and the log's cost out of CPU and memory, and percentiles.

use super::*;

fn sample(dt_ms: u64) -> Sample {
    Sample {
        dt_ms,
        interval_ms: 1000,
        ..Sample::default()
    }
}

fn cpu(dt_ms: u64, pct: u64) -> Sample {
    Sample {
        cpu_pct_x100: Some(pct),
        cpu_window_s: Some(1),
        ..sample(dt_ms)
    }
}

fn stats_of(samples: &[Sample]) -> Stats {
    let mut acc = Acc::default();
    for s in samples {
        acc.add(s);
    }
    acc.stats()
}

#[test]
fn nothing_added_has_no_figures() {
    assert_eq!(stats_of(&[]), Stats::default());
    assert_eq!(stats_of(&[cpu(0, 500)]), Stats::default());
}

#[test]
fn cpu_counts_for_the_time_each_sample_stands_for() {
    let s = stats_of(&[cpu(1000, 100), cpu(3000, 500)]);
    assert_eq!(s.time_ms, 4000);
    assert_eq!(s.cpu_mean, Some(400));
    assert_eq!((s.cpu_p95, s.cpu_max), (Some(500), Some(500)));
    // Three quarters of the time is at 5%, so the 75th percentile is 5% and the 25th 1%.
    assert_eq!(percentile(&[(100, 1000), (500, 3000)], 25), Some(100));
    assert_eq!(percentile(&[(100, 1000), (500, 3000)], 26), Some(500));
    assert_eq!(percentile(&[], 95), None);
    assert_eq!(percentile(&[(7, 0)], 95), None);
}

#[test]
fn a_short_spike_is_the_max_but_not_the_p95() {
    let mut samples: Vec<Sample> = (0..99).map(|_| cpu(1000, 100)).collect();
    samples.push(cpu(1000, 900));
    let s = stats_of(&samples);
    assert_eq!((s.cpu_p95, s.cpu_max), (Some(100), Some(900)));
}

#[test]
fn what_the_profiler_cost_is_taken_out_of_the_window_it_stands_in() {
    // 5 ms of the sampler in a one second window: 0.50%.
    let one = Sample {
        self_wall_us: 5000,
        ..cpu(1000, 300)
    };
    let s = stats_of(&[one]);
    assert_eq!(
        (s.cpu_mean, s.cpu_own, s.cpu_mean_wo),
        (Some(300), Some(50), Some(250))
    );
    // The same cost in a ten second window is a tenth as much.
    let ps = Sample {
        cpu_window_s: Some(10),
        self_wall_us: 100_000,
        ..cpu(1000, 300)
    };
    assert_eq!(stats_of(&[ps]).cpu_own, Some(100));
}

#[test]
fn the_logs_busy_time_is_taken_out_over_the_time_the_sample_stands_for() {
    let logged = Sample {
        log_busy_us: 2000,
        self_wall_us: 3000,
        ..cpu(1000, 300)
    };
    let s = stats_of(&[logged]);
    assert_eq!((s.cpu_own, s.cpu_mean_wo), (Some(50), Some(250)));
    let longer = Sample {
        log_busy_us: 2000,
        ..cpu(2000, 300)
    };
    assert_eq!(stats_of(&[longer]).cpu_own, Some(10));
}

#[test]
fn with_no_self_cost_the_figures_are_as_measured() {
    let s = stats_of(&[cpu(1000, 120), cpu(1000, 240)]);
    assert_eq!(s.cpu_own, Some(0));
    assert_eq!((s.cpu_mean, s.cpu_mean_wo), (Some(180), Some(180)));
    assert_eq!((s.cpu_p95, s.cpu_p95_wo), (Some(240), Some(240)));
    assert_eq!((s.cpu_max, s.cpu_max_wo), (Some(240), Some(240)));
}

#[test]
fn a_self_cost_above_the_cpu_leaves_nothing_and_no_more_than_the_cpu_is_called_its_own() {
    let s = stats_of(&[Sample {
        self_wall_us: 50_000,
        ..cpu(1000, 100)
    }]);
    assert_eq!(
        (s.cpu_mean_wo, s.cpu_own, s.cpu_max_wo),
        (Some(0), Some(100), Some(0))
    );
}

#[test]
fn a_window_of_zero_seconds_is_read_as_the_interval() {
    let s = stats_of(&[Sample {
        cpu_window_s: Some(0),
        self_wall_us: 5000,
        ..cpu(1000, 300)
    }]);
    assert_eq!(s.cpu_own, Some(50));
}

fn rss(dt_ms: u64, rss: u64, est: u64) -> Sample {
    Sample {
        rss: Some(rss),
        self_rss_est: est,
        ..sample(dt_ms)
    }
}

#[test]
fn memory_is_averaged_over_time_and_its_peak_kept() {
    let s = stats_of(&[
        rss(1000, 20_000_000, 1_000_000),
        rss(1000, 30_000_000, 3_000_000),
    ]);
    assert_eq!(
        (s.rss_mean, s.rss_mean_wo, s.rss_own),
        (Some(25_000_000), Some(23_000_000), Some(2_000_000))
    );
    assert_eq!(
        (s.rss_peak, s.rss_peak_wo),
        (Some(30_000_000), Some(27_000_000))
    );
    let w = stats_of(&[rss(1000, 10, 0), rss(3000, 30, 0)]);
    assert_eq!(w.rss_mean, Some(25));
}

#[test]
fn the_peak_without_the_profiler_is_the_highest_figure_after_the_subtraction() {
    // The highest reading is mostly the profiler's.
    let s = stats_of(&[rss(1000, 10_000_000, 0), rss(1000, 12_000_000, 5_000_000)]);
    assert_eq!(
        (s.rss_peak, s.rss_peak_wo),
        (Some(12_000_000), Some(10_000_000))
    );
    let more_than_all = stats_of(&[rss(1000, 100, 500)]);
    assert_eq!(
        (more_than_all.rss_mean_wo, more_than_all.rss_own),
        (Some(0), Some(100))
    );
}

#[test]
fn samples_without_cpu_or_memory_leave_those_figures_out() {
    let s = stats_of(&[sample(1000)]);
    assert_eq!((s.cpu_mean, s.rss_mean, s.rss_peak), (None, None, None));
    assert_eq!(s.time_ms, 1000);
}

fn frames(dt_ms: u64, frames: u64, mean_us: u64, bytes: u64) -> Sample {
    Sample {
        frames,
        frame_mean_us: mean_us,
        bytes,
        ..sample(dt_ms)
    }
}

#[test]
fn per_frame_figures_count_for_their_frames_and_per_second_ones_for_their_time() {
    let s = stats_of(&[frames(1000, 10, 500, 1000), frames(1000, 30, 1500, 6000)]);
    assert_eq!(s.frame_mean_us, Some(1250));
    assert_eq!(s.bytes_per_frame, Some(175));
    assert_eq!(s.bytes_per_s, Some(3500));
    let longer = stats_of(&[frames(1000, 10, 500, 1000), frames(3000, 30, 1500, 6000)]);
    assert_eq!(longer.bytes_per_s, Some(4750));
}

#[test]
fn bytes_per_second_follow_the_interval_the_bytes_were_sent_in() {
    let s = stats_of(&[Sample {
        interval_ms: 2000,
        ..frames(2000, 1, 1, 4000)
    }]);
    assert_eq!(s.bytes_per_s, Some(2000));
}

#[test]
fn each_phase_has_its_share_of_frame_time() {
    let s = stats_of(&[Sample {
        phase_mean_us: [100, 0, 300, 600],
        ..frames(1000, 10, 1000, 0)
    }]);
    assert_eq!(s.phase_share, [Some(1000), Some(0), Some(3000), Some(6000)]);
    assert_eq!(stats_of(&[sample(1000)]).phase_share, [None; PHASES]);
}

#[test]
fn a_ratio_rounds_to_the_nearest() {
    assert_eq!(ratio(5, 2), Some(3));
    assert_eq!(ratio(4, 3), Some(1));
    assert_eq!(ratio(1, 0), None);
    assert_eq!(ratio(u128::MAX, 1), Some(u64::MAX));
}

#[test]
fn a_hostile_run_file_adds_up_without_overflowing() {
    let hostile = Sample {
        dt_ms: u64::MAX,
        interval_ms: 1,
        cpu_pct_x100: Some(u64::MAX),
        cpu_window_s: Some(u64::MAX),
        rss: Some(u64::MAX),
        frames: u64::MAX,
        hidden: false,
        counted: false,
        bytes: u64::MAX,
        frame_mean_us: u64::MAX,
        phase_mean_us: [u64::MAX; PHASES],
        ships: u64::MAX,
        working: u64::MAX,
        size: Some((u64::MAX, u64::MAX)),
        self_wall_us: u64::MAX,
        self_rss_est: u64::MAX,
        log_busy_us: u64::MAX,
        footprint: Some(u64::MAX),
        footprint_ms: u64::MAX,
        footprint_read_ms: u64::MAX,
        cpu_read_ms: u64::MAX,
        footprint_call_us: u64::MAX,
    };
    let s = stats_of(&[hostile.clone(), hostile]);
    assert_eq!(s.time_ms, u64::MAX);
    assert_eq!(s.frame_mean_us, Some(1));
    assert_eq!(s.rss_peak, Some(u64::MAX));
    assert_eq!(s.footprint_p99, Some(u64::MAX));
    // Saturated sums are no longer in proportion, but each share stays a share.
    assert!(s.phase_share.iter().all(|p| p.is_some_and(|p| p <= 10_000)));
}

/// A sample a second long whose footprint of `bytes` stands for `ms`.
fn footprint(bytes: u64, ms: u64) -> Sample {
    Sample {
        footprint: Some(bytes),
        footprint_ms: ms,
        footprint_call_us: 500,
        ..sample(1000)
    }
}

#[test]
fn footprint_mean_median_and_p99_weigh_each_reading_by_its_time() {
    let s = stats_of(&[footprint(100, 1000), footprint(10, 9000)]);
    assert_eq!(s.footprint_mean, Some(19));
    assert_eq!((s.footprint_median, s.footprint_p99), (Some(10), Some(100)));
    // 1000 us of calls in 2 s is 0.05% of a core.
    assert_eq!(s.footprint_calls, Some(5));
}

#[test]
fn an_even_split_of_the_weight_gives_the_middle_of_the_two() {
    let readings = [40, 10, 30, 20].map(|bytes| footprint(bytes, 11_000));
    assert_eq!(stats_of(&readings).footprint_median, Some(25));
    assert_eq!(stats_of(&readings[..3]).footprint_median, Some(30));
    let mut many = vec![footprint(1, 1000); 98];
    many.extend([footprint(9, 1000), footprint(9, 1000)]);
    assert_eq!(stats_of(&many).footprint_p99, Some(9));
}

#[test]
fn samples_without_a_footprint_give_no_figure_for_it() {
    let s = stats_of(&[sample(1000), sample(1000)]);
    assert_eq!(
        (s.footprint_mean, s.footprint_median, s.footprint_p99),
        (None, None, None)
    );
    assert_eq!(s.footprint_calls, None);
}
