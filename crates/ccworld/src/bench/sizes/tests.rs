//! Tests for the per-size bench: the memory reading, the report line and the sizes it covers.

use ccworld_term::Caps;

use super::super::tests::{settled, settled_for};
use super::*;
use crate::bench::budget::{BYTES_PER_FRAME, CHANGED_CELLS_SNOW};
use crate::bench::schedule::Schedule;

#[test]
fn the_sizes_rise_and_start_at_the_smallest_window() {
    assert_eq!(SIZES[0], (136, 40));
    assert_eq!(SIZES.len(), 4);
    assert!(SIZES.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1));
}

#[test]
fn status_kb_reads_the_number_after_its_key() {
    let text = "Name:\tccworld\nVmPeak:\t  900 kB\nVmHWM:\t   26500 kB\nVmRSS:\t 20000 kB\n";
    assert_eq!(status_kb(text, "VmHWM"), Some(26_500));
    assert_eq!(status_kb(text, "VmRSS"), Some(20_000));
    assert_eq!(status_kb(text, "VmSwap"), None);
    assert_eq!(status_kb("VmHWM:\tmany kB\n", "VmHWM"), None);
}

#[test]
fn the_process_holds_some_memory() {
    assert!(peak_rss_kb() > 1_000, "{}", peak_rss_kb());
}

#[test]
fn a_size_measures_its_frames_and_its_scene() {
    let r = measure_size(3, 136, 40, Schedule::Fps5);
    assert_eq!((r.cols, r.rows), (136, 40));
    assert!(r.scene_us > 0 && r.rss_kb > 0);
    assert!(r.bytes.mean > 0 && r.changed_cells.mean > 0 && r.frame_us.max > 0);
    assert!(r.changed_cells.max <= 136 * 40);
    // Rounded from the sum, so at or just above the share of the rounded-down mean.
    let floored = (r.changed_cells.mean * 10_000).div_ceil(136 * 40);
    let figures = r.figures();
    let share = figures.iter().find(|f| f.key == "changed_cells").unwrap();
    assert!((floored..=floored + 2).contains(&share.value));
    assert_eq!(share.budget, Some(CHANGED_CELLS_SNOW.key));
}

#[test]
fn the_share_is_the_mean_cells_over_the_window_in_tenths_of_a_percent() {
    let r = SizeReport {
        cols: 100,
        rows: 50,
        changed_cells: Stats {
            mean: 275,
            ..Stats::default()
        },
        ..SizeReport::default()
    };
    assert_eq!(r.share_permille(), 55);
}

#[test]
fn each_report_is_one_line_with_its_numbers() {
    let r = SizeReport {
        cols: 100,
        rows: 50,
        scene_us: 7,
        frame_us: Stats {
            mean: 11,
            p95: 0,
            p99: 12,
            max: 0,
        },
        changed_cells: Stats {
            mean: 275,
            p95: 300,
            p99: 0,
            max: 0,
        },
        bytes: Stats {
            mean: 1000,
            p95: 2000,
            p99: 0,
            max: 3000,
        },
        rss_kb: 4242,
        ..SizeReport::default()
    };
    let mut out = Vec::new();
    assert!(write_sizes(&[r, r], &mut out).is_ok());
    let want = "size 100x50 · scene µs 7 · frame µs 11/12 · changed cells 275/300 (5.5%) · bytes 1000/2000/3000 · rss KB 4242\n";
    assert_eq!(String::from_utf8_lossy(&out), want.repeat(2));
}

#[test]
fn measuring_all_sizes_gives_a_report_per_size_in_order() {
    let reports = measure_sizes(1, Schedule::Fps5);
    let got: Vec<(u16, u16)> = reports.iter().map(|r| (r.cols, r.rows)).collect();
    assert_eq!(got, SIZES);
}

/// Pinned means, in tenths of a percent of the cells, of the settled full fleet at the sizes
/// that have no pin in `bench/tests.rs` (136 x 40 and 272 x 80 have theirs there).
const PINS: [((u16, u16), u64); 2] = [((204, 60), 91), ((408, 120), 31)];

/// Mean of `v`, rounded down.
fn mean(v: &[u64]) -> u64 {
    v.iter().sum::<u64>() / v.len() as u64
}

#[test]
fn every_size_stays_under_the_byte_and_changed_cell_budgets_and_holds_its_pin() {
    for (cols, rows) in SIZES {
        let (changed, bytes, cells) = settled(cols, rows, Caps { text_scale: true });
        let share = mean(&changed) * 1000 / cells;
        let mean_bytes = mean(&bytes);
        assert!(
            BYTES_PER_FRAME.holds(mean_bytes),
            "{cols}x{rows}: {mean_bytes} bytes a frame"
        );
        assert!(
            CHANGED_CELLS_SNOW.holds(share * 10),
            "{cols}x{rows}: {share} per mille of the cells"
        );
        if let Some((_, pin)) = PINS.iter().find(|(size, _)| *size == (cols, rows)) {
            assert!(
                share.abs_diff(*pin) <= 5,
                "{cols}x{rows}: pinned {pin}, measured {share}"
            );
        }
    }
}

/// Frames counted for a window past the benched sizes: four sea steps and two turns of the
/// beam, so the mean is exact (see `settled_for`).
const LARGE_COUNTED: u32 = 80;

#[test]
fn a_window_past_the_benched_sizes_keeps_the_byte_budget_too() {
    let view = crate::bench::full::full_fleet(crate::bench::NOW_MS, true);
    // Before the snow and the beam stopped growing with the window the mean here was 118,293
    // bytes. Larger windows are recorded in `CONSTRAINTS.md`, not run: 1000 x 400 takes a
    // minute in a test build, and the caps are tested where they are made.
    let caps = Caps { text_scale: true };
    let (changed, bytes, cells) = settled_for(&view, (680, 200), caps, LARGE_COUNTED, None);
    let (mean_bytes, share) = (mean(&bytes), mean(&changed) * 1000 / cells);
    assert!(
        BYTES_PER_FRAME.holds(mean_bytes),
        "{mean_bytes} bytes a frame"
    );
    assert!(mean_bytes > 44_000, "{mean_bytes} bytes a frame");
    assert!(
        CHANGED_CELLS_SNOW.holds(share * 10),
        "{share} per mille of the cells"
    );
}
