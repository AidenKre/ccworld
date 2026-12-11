//! Tests for the schedules and their sums, over made-up samples but for one that composes
//! 8 frames in a small window.

use super::*;
use crate::bench::scenario::Scenario;
use crate::bench::{NOW_MS, Profile, measure_at, tick_times};

#[test]
fn at_5_fps_the_instants_are_the_ticks() {
    for i in 0..12 {
        assert_eq!(Schedule::Fps5.instant(i), tick_times(i));
    }
}

#[test]
fn at_10_fps_a_frame_follows_100_ms_after_each_tick() {
    let at: Vec<u64> = (0..5).map(|i| Schedule::Fps10.instant(i).0).collect();
    assert_eq!(at, [0, 100, 200, 300, 400]);
    assert_eq!(Schedule::Fps10.instant(3), (300, NOW_MS + 300));
    assert_eq!(Schedule::Fps10.instant(4), tick_times(2));
}

#[test]
fn only_5_and_10_are_schedules() {
    assert_eq!(Schedule::of_fps(5), Some(Schedule::Fps5));
    assert_eq!(Schedule::of_fps(10), Some(Schedule::Fps10));
    for fps in [0, 1, 4, 6, 9, 11, 20] {
        assert_eq!(Schedule::of_fps(fps), None, "{fps}");
    }
    assert_eq!(Schedule::default(), Schedule::Fps5);
    assert_eq!((Schedule::Fps5.fps(), Schedule::Fps10.fps()), (5, 10));
}

#[test]
fn a_period_sums_its_frames_and_the_last_may_be_short() {
    let samples = [(1, 10, 100), (2, 20, 200), (3, 30, 300)];
    assert_eq!(Schedule::Fps5.periods(&samples), samples);
    assert_eq!(
        Schedule::Fps10.periods(&samples),
        [(3, 30, 300), (3, 30, 300)]
    );
}

#[test]
fn a_second_is_the_rate_over_the_time_its_frames_cover() {
    // Three frames at 10 fps are 0.3 s; the short period counts as one of the two periods.
    let cost = Cost::of(Schedule::Fps10, &[(1, 10, 100), (2, 20, 200), (6, 60, 600)]);
    assert_eq!(
        (cost.second_us, cost.second_cells, cost.second_bytes),
        (30, 300, 3_000)
    );
    assert_eq!(cost.period_bytes.mean, 450);
    assert_eq!((cost.period_bytes.max, cost.period_us.max), (600, 6));
    assert_eq!(cost.period_cells.mean, 45);
    assert_eq!(cost.fps, 10);
    let five = Cost::of(Schedule::Fps5, &[(1, 10, 100), (3, 30, 300)]);
    assert_eq!(
        (
            five.second_us,
            five.second_cells,
            five.second_bytes,
            five.fps
        ),
        (10, 100, 1_000, 5)
    );
}

#[test]
fn no_frames_cost_nothing() {
    let cost = Cost::of(Schedule::Fps5, &[]);
    assert_eq!(
        (cost.period_bytes, cost.second_bytes),
        (Stats::default(), 0)
    );
}

#[test]
fn the_p99_is_of_single_frames_not_of_periods() {
    let cost = Cost::of(Schedule::Fps10, &[(700, 0, 0), (500, 0, 0)]);
    assert_eq!(cost.frame_p99_us, 700);
    assert_eq!((cost.period_us.mean, cost.period_us.p99), (1_200, 1_200));
}

#[test]
fn the_budgets_are_judged_on_periods_and_a_second_is_only_recorded() {
    // Two frames of 60,000 B are each under 100,000 B; their period is not.
    let cost = Cost::of(Schedule::Fps10, &[(2_000, 60, 60_000), (1_500, 60, 60_000)]);
    let got: Vec<_> = cost
        .figures("w", 1_000)
        .into_iter()
        .map(|f| (f.key, f.value, f.budget))
        .collect();
    assert_eq!(
        got,
        [
            ("frame_mean", 3_500, Some("frame_mean")),
            ("frame_p99", 2_000, Some("frame_p99")),
            ("cells_mean", 120, None),
            ("cells_p95", 120, None),
            ("changed_cells", 1_200, Some("changed_cells")),
            ("bytes_per_frame", 120_000, Some("bytes_per_frame")),
            ("bytes_p95", 120_000, None),
            ("bytes_max", 120_000, None),
            ("bytes_per_second", 600_000, None),
            ("cells_per_second", 6_000, None),
            ("work_us_per_second", 17_500, None),
            ("frames_per_second", 10, None),
        ]
    );
}

#[test]
fn a_periods_share_is_rounded_up_from_the_sum_of_its_cells() {
    // 435,300 cells in 200 periods: 2,176.5 a period, 10.002% of 272 x 80.
    let mut samples = vec![(0, 2_176, 0); 100];
    samples.extend([(0, 2_177, 0); 100]);
    let figures = Cost::of(Schedule::Fps5, &samples).figures("w", 21_760);
    let share = |key| figures.iter().find(|f| f.key == key).unwrap().value;
    assert_eq!(share("changed_cells"), 1_001);
    assert_eq!(share("cells_per_second"), 5_002);
}

#[test]
fn the_period_and_second_lines_carry_their_numbers() {
    let cost = Cost::of(Schedule::Fps10, &[(7, 100, 1_000), (5, 23, 500)]);
    let mut out = Vec::new();
    cost.write("w", 1_000, &mut out).unwrap();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "period · w · bytes 1500/1500/1500 · changed cells 123 (12.30%) · work µs 12 · single frame µs p99 7\n\
         second · w · bytes 7500 · changed cells 61.50% · work µs 60 · frames 10\n"
    );
}

#[test]
fn at_5_fps_a_periods_bytes_and_cells_are_the_samples_measured() {
    let cells_and_bytes = |s: &[Sample]| s.iter().map(|s| (s.1, s.2)).collect::<Vec<_>>();
    let five = measure_at(8, Scenario::of(Profile::Basic, 136, 40, Schedule::Fps5));
    assert_eq!(five.len(), 8);
    assert_eq!(
        cells_and_bytes(&Schedule::Fps5.periods(&five)),
        cells_and_bytes(&five)
    );
    let ten = measure_at(8, Scenario::of(Profile::Basic, 136, 40, Schedule::Fps10));
    assert_eq!(ten.len(), 16, "8 ticks, two frames each");
    assert_eq!(Schedule::Fps10.periods(&ten).len(), 8);
    assert_eq!(cells_and_bytes(&ten)[0], cells_and_bytes(&five)[0]);
}
