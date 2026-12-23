//! Tests for the benchmark frame: statistics, the synthetic inputs and the report line.

use crate::ui::text::LocalTime;
use std::collections::BTreeSet;

use super::budget::CHANGED_CELLS_SNOW;
use super::full::{VOYAGER, full_fleet};
use super::*;
use crate::world::motion::STARTUP_SAIL_MAX_MS;

mod cold;
mod marker;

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
    assert_eq!(text.lines().count(), 8 + 3 * sizes::SIZES.len());
    for (cols, rows) in sizes::SIZES {
        let label = format!("size {cols}x{rows} · scene µs ");
        assert!(
            text.lines().any(|l| l.starts_with(&label)),
            "missing {label}"
        );
    }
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
    assert_eq!((fleet.total, fleet.hidden.len()), (12, 0));
    for (i, s) in fleet.ships.iter().enumerate() {
        let n = u32::try_from(i).unwrap_or(0);
        assert_eq!(s.pid, 1000 + n);
        assert_eq!(s.id, format!("bench-session-{i:02}"));
        assert_eq!(s.tokens_per_min, (40 + n) * 60);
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
    let r = run_bench_unsized(3, &mut out).unwrap_or_default();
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
    let r = run_bench_unsized(3, &mut out).unwrap_or_default();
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

/// Frames composed before the counted ones: past the sail-in, the voyage, the flare and the
/// freeze-over, so only what runs forever is left.
const SETTLE_FRAMES: u32 = 100;
/// Consecutive 200 ms ticks counted after the settling.
const COUNTED_FRAMES: u32 = 50;

/// The full fleet at `cols` x `rows`, settled: per counted frame, the cells that differ from
/// the frame before and the bytes `diff` writes; and the cells in a frame.
pub(super) fn settled(cols: u16, rows: u16, caps: Caps) -> (Vec<u64>, Vec<u64>, u64) {
    settled_view(&full_fleet(NOW_MS, true), cols, rows, caps, None)
}

/// `settled` for any fleet, with ship number `pick` of it selected, if any.
fn settled_view(
    view: &FleetView,
    cols: u16,
    rows: u16,
    caps: Caps,
    pick: Option<usize>,
) -> (Vec<u64>, Vec<u64>, u64) {
    settled_for(view, (cols, rows), caps, COUNTED_FRAMES, pick)
}

/// `settled_view` over `counted` frames: a whole number of periods of every effect (a repaint
/// of the sky every 20 frames, up to four of them where it is held) makes the mean exact.
pub(super) fn settled_for(
    view: &FleetView,
    (cols, rows): (u16, u16),
    caps: Caps,
    counted: u32,
    pick: Option<usize>,
) -> (Vec<u64>, Vec<u64>, u64) {
    let mut composer = Composer::new();
    let mut prev: Option<Frame> = None;
    let (mut changed, mut bytes) = (Vec::new(), Vec::new());
    for i in 0..SETTLE_FRAMES + counted {
        let (t_ms, now_ms) = tick_times(i);
        let input = ComposeInput {
            view,
            selected: pick.map(|p| view.ships[p].id.as_str()),
            rename: None,
            notices: &[],
            now_ms,
            local: LocalTime::utc(),
            t_ms,
            sea_ice: SeaIce::Auto,
            ice_start: 0,
        };
        let frame = composer.compose(&input, cols, rows);
        let mut out = Vec::new();
        diff(prev.as_ref(), &frame, caps, &mut out);
        if let (true, Some(p)) = (i >= SETTLE_FRAMES, prev.as_ref()) {
            let n = p.cells().zip(frame.cells()).filter(|(a, b)| a != b);
            changed.push(n.count() as u64);
            bytes.push(out.len() as u64);
        }
        prev = Some(frame);
    }
    (changed, bytes, u64::from(cols) * u64::from(rows))
}

#[test]
fn the_full_fleet_has_every_effect_on_at_once() {
    let arrived = full_fleet(NOW_MS, true);
    let n = |f: fn(&Activity) -> bool| arrived.ships.iter().filter(|s| f(&s.activity)).count();
    assert_eq!(arrived.ships.len(), 12);
    assert_eq!(n(|a| matches!(a, Activity::Working)), 4);
    assert_eq!(n(|a| matches!(a, Activity::Error { .. })), 2);
    assert_eq!(n(|a| matches!(a, Activity::Limited { .. })), 3);
    assert_eq!(n(|a| matches!(a, Activity::Blocked { .. })), 3);
    let crews: Vec<u32> = arrived.ships[..4].iter().map(|s| s.subagents).collect();
    assert_eq!(crews, [12, 8, 4, 2]);
    assert!(arrived.ships[..4].iter().all(|s| s.tokens_per_min >= 5_400));
    assert!(arrived.plan_limit.is_some());
    let before = full_fleet(NOW_MS, false);
    assert_eq!(before.ships[VOYAGER].activity, Activity::Working);
    assert!(matches!(
        arrived.ships[VOYAGER].activity,
        Activity::Blocked { .. }
    ));
}

#[test]
fn the_full_profile_prints_its_own_two_lines() {
    let mut out = Vec::new();
    assert!(run_bench_unsized(3, &mut out).is_ok());
    let text = String::from_utf8_lossy(&out).into_owned();
    let full: Vec<&str> = text.lines().filter(|l| l.starts_with("full · ")).collect();
    assert_eq!(full.len(), 2, "{text}");
    assert!(full[0].starts_with("full · frames 3 · frame µs "));
    assert!(full[1].starts_with("full · start-up frames 30 · "));
}

/// Mean share of the frame's cells that change per tick, in tenths of a percent.
fn mean_share_permille((changed, _, cells): &(Vec<u64>, Vec<u64>, u64)) -> u64 {
    changed.iter().sum::<u64>() * 1000 / (changed.len() as u64 * cells)
}

/// Pinned means, in tenths of a percent of the cells, of the settled full fleet in a 272 x 80
/// window, which shows the same harbour as 136 x 40 with four times the sea round it, and
/// stars, swell and snow in proportion to the area.
const PIN_FINE: u64 = 55;
/// As `PIN_FINE`, for the 136 x 40 window.
const PIN_COARSE: u64 = 125;

#[test]
fn the_full_fleet_at_the_plan_limit_writes_under_forty_thousand_bytes_a_frame() {
    for (cols, rows, text_scale) in [(272, 80, true), (136, 40, false)] {
        let (_, bytes, _) = settled(cols, rows, Caps { text_scale });
        let mean = bytes.iter().sum::<u64>() / bytes.len() as u64;
        assert!(mean < 40_000, "{cols}x{rows}: {mean} bytes a frame");
    }
}

#[test]
fn twelve_ships_frozen_in_crystal_hold_the_byte_and_cell_budgets() {
    let mut view = full_fleet(NOW_MS, true);
    for s in &mut view.ships {
        s.cache = Some(crate::model::types::CacheClock {
            sent_ms: NOW_MS - 3_700_000,
            lifetime_ms: 3_600_000,
            tokens: 158_000,
        });
    }
    for (cols, rows, text_scale) in [(272, 80, true), (136, 40, false)] {
        let run = settled_view(&view, cols, rows, Caps { text_scale }, None);
        let mean = run.1.iter().sum::<u64>() / run.1.len() as u64;
        assert!(mean < 40_000, "{cols}x{rows}: {mean} bytes a frame");
        let share = mean_share_permille(&run);
        assert!(
            CHANGED_CELLS_SNOW.holds(share * 10),
            "{cols}x{rows}: {share} per mille"
        );
    }
}

#[test]
fn fine_ambient_changed_cells_hold_the_budget_and_the_pinned_mean() {
    let run = settled(COLS, ROWS, Caps { text_scale: true });
    assert_eq!(run.0.len(), COUNTED_FRAMES as usize);
    let share = mean_share_permille(&run);
    assert!(
        CHANGED_CELLS_SNOW.holds(share * 10),
        "{share} per mille of the cells change per tick"
    );
    assert!(
        share.abs_diff(PIN_FINE) <= 5,
        "pinned {PIN_FINE} per mille, measured {share}"
    );
}

#[test]
fn coarse_ambient_changed_cells_are_pinned() {
    let run = settled(136, 40, Caps { text_scale: false });
    let share = mean_share_permille(&run);
    assert!(
        CHANGED_CELLS_SNOW.holds(share * 10),
        "{share} per mille of the cells change per tick"
    );
    assert!(
        share.abs_diff(PIN_COARSE) <= 5,
        "pinned {PIN_COARSE} per mille, measured {share}"
    );
}

#[test]
fn the_full_fleet_carries_its_times_and_numbers() {
    let view = full_fleet(NOW_MS, true);
    let at = |i: usize| &view.ships[i];
    assert_eq!(
        at(4).activity,
        Activity::Error {
            message: "request failed".to_string(),
            since_ms: NOW_MS - 90_000
        }
    );
    assert_eq!(
        at(7).activity,
        Activity::Limited {
            resets_at_s: NOW_MS / 1000 + 3_600,
            since_ms: NOW_MS - 120_000
        }
    );
    let blocked = |i: usize| match at(i).activity {
        Activity::Blocked { since_ms, .. } => since_ms,
        _ => 0,
    };
    assert_eq!(blocked(9), NOW_MS - 39_000);
    assert_eq!(blocked(11), NOW_MS - 41_000);
    assert_eq!(at(5).pid, 1005);
    assert_eq!(at(0).turn_started_ms, Some(NOW_MS - 20_000));
    let resets = view.plan_limit.as_ref().map(|l| l.resets_at_s);
    assert_eq!(resets, Some(NOW_MS / 1000 + 3_600));
}

#[test]
fn the_full_run_turns_the_voyager_at_the_first_recorded_frame() {
    let frames = STARTUP_FRAMES + 3;
    let got = measure_profile(frames, Profile::Full);
    let view = |arrived| full_fleet(NOW_MS, arrived);
    let (before, after) = (view(false), view(true));
    let mut composer = Composer::new().creeping();
    composer.set_pictures(true);
    let mut prev: Option<Frame> = None;
    let mut pictures = ccworld_term::graphics::Layer::default();
    for i in 0..frames {
        let (t_ms, now_ms) = tick_times(i);
        let input = ComposeInput {
            view: if i >= STARTUP_FRAMES { &after } else { &before },
            selected: None,
            rename: None,
            notices: &[],
            now_ms,
            local: LocalTime::utc(),
            t_ms,
            sea_ice: SeaIce::Auto,
            ice_start: 0,
        };
        let frame = composer.compose(&input, COLS, ROWS);
        let mut out = Vec::new();
        let cells = diff(prev.as_ref(), &frame, CAPS, &mut out) as u64;
        pictures.set(composer.sprites());
        pictures.append(prev.is_none(), Some(CELL), &mut out);
        assert_eq!(
            (got[i as usize].1, got[i as usize].2),
            (cells, out.len() as u64),
            "frame {i}"
        );
        prev = Some(frame);
    }
}

#[test]
fn the_full_lines_report_the_recorded_and_the_start_up_frames_apart() {
    let mut out = Vec::new();
    assert!(run_bench_unsized(3, &mut out).is_ok());
    let text = String::from_utf8_lossy(&out).into_owned();
    let all = measure_profile(STARTUP_FRAMES + 3, Profile::Full);
    let (start, recorded) = all.split_at(STARTUP_FRAMES as usize);
    let tail = |of: &[Sample], last: fn(&Stats) -> u64, cells: fn(&Stats) -> u64| {
        let c = stats(&mut of.iter().map(|s| s.1).collect::<Vec<_>>());
        let b = stats(&mut of.iter().map(|s| s.2).collect::<Vec<_>>());
        (cells(&c), last(&c), b.mean)
    };
    let (mean, p95, bytes) = tail(recorded, |c| c.p95, |c| c.mean);
    let line = text
        .lines()
        .find(|l| l.starts_with("full · frames 3"))
        .unwrap_or("");
    assert!(
        line.contains(&format!("changed cells {mean}/{p95} · bytes {bytes}/")),
        "{line}"
    );
    let (mean, max, bytes) = tail(start, |c| c.max, |c| c.mean);
    let line = text
        .lines()
        .find(|l| l.starts_with("full · start-up"))
        .unwrap_or("");
    assert!(
        line.contains(&format!("changed cells {mean}/{max} · bytes {bytes}/")),
        "{line}"
    );
}
