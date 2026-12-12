//! Tests that the top bar's countdown is the only thing a second of the wall clock changes in a
//! composed frame, and that a snow frame after a tick that moved it still equals a whole compose.

use super::*;
use crate::model::types::{Usage, UsageWindow};
use crate::world::snowfall::Snow;

/// A fleet whose five-hour window resets 2 h and 5 s after `NOW_MS` and whose seven-day window
/// resets 3 days and half an hour after it.
fn counting() -> FleetView {
    let window = |after_s| UsageWindow {
        used_pct: 30,
        resets_at_s: NOW_MS / 1000 + after_s,
    };
    FleetView {
        usage: Some(Usage {
            five_hour: Some(window(7205)),
            seven_day: Some(window(3 * 86_400 + 1800)),
        }),
        ..FleetView::default()
    }
}

/// The cells at which two frames of the same size differ.
fn differing(a: &Frame, b: &Frame) -> Vec<(u16, u16)> {
    (0..a.rows())
        .flat_map(|row| (0..a.cols()).map(move |col| (col, row)))
        .filter(|&(col, row)| a.get(col, row) != b.get(col, row))
        .collect()
}

#[test]
fn a_second_of_wall_clock_changes_only_the_countdowns_digit() {
    let v = counting();
    let at = |now_ms| {
        let mut composer = warmed(&v);
        let tick = ComposeInput {
            now_ms,
            ..input(&v, None)
        };
        composer.compose(&tick, 136, 40)
    };
    assert_eq!(
        at(NOW_MS),
        at(NOW_MS + 999),
        "within a second nothing changes"
    );
    let cells = differing(&at(NOW_MS), &at(NOW_MS + 1000));
    assert_eq!(cells.len(), 1, "{cells:?}");
    assert_eq!(cells[0].1, 0, "on the top row: {cells:?}");
}

#[test]
fn a_snow_frame_after_a_tick_that_moved_the_countdown_equals_a_whole_compose() {
    let v = counting();
    for level in [Snow::Normal, Snow::Heavy, Snow::ExtraHeavy] {
        let (mut fast, mut whole) = (warmed(&v), warmed(&v));
        fast.set_snow(level);
        whole.set_snow(level);
        for i in 0..12 {
            let t_ms = T0 + 200 * i;
            let tick = ComposeInput {
                t_ms,
                now_ms: NOW_MS + 200 * i,
                ..input(&v, None)
            };
            let mut a = fast.compose(&tick, 136, 40);
            assert_eq!(a, whole.compose(&tick, 136, 40), "{level:?} tick {i}");
            let touched = fast.snow_frame(t_ms + 100, &mut a);
            assert!(touched.is_some(), "{level:?} tick {i}: a patch");
            let b = whole.compose_snowed(&tick, t_ms + 100, 136, 40);
            assert_eq!(a, b, "{level:?} tick {i}");
        }
    }
}
