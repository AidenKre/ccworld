//! Tests of the frame between two ticks that moves only the flakes: it must give, cell for
//! cell, what a whole compose gives with the snow at that moment and all else at the tick's
//! (docs/decisions/0122).

use super::*;
use crate::world::snowfall::Snow;

/// The levels that ask for frames between ticks.
const FAST: [Snow; 3] = [Snow::Medium, Snow::Heavy, Snow::ExtraHeavy];

/// What a run of ticks needs: how big the window is, the fleet at each tick and what to
/// tell both composers before it.
struct Run<'a> {
    size: (u16, u16),
    ticks: u64,
    views: &'a dyn Fn(u64) -> FleetView,
    prepare: &'a dyn Fn(u64, &mut Composer),
}

/// Draws `run` on two composers told `level`: one draws every tick whole and the 100 ms
/// after it as a snow frame, the other draws both whole, as the lockstep of the encoder's
/// memory needs. Fails on the first cell that differs, and returns how many cells the snow
/// frames changed.
fn compare(level: Snow, run: &Run) -> usize {
    let (cols, rows) = run.size;
    let (mut fast, mut whole) = (Composer::new(), Composer::new());
    fast.set_snow(level);
    whole.set_snow(level);
    let mut changed = 0;
    for i in 0..run.ticks {
        (run.prepare)(i, &mut fast);
        (run.prepare)(i, &mut whole);
        let v = (run.views)(i);
        let t_ms = T0 + 200 * i;
        let tick = ComposeInput {
            t_ms,
            now_ms: NOW_MS + 200 * i,
            ..input(&v, None)
        };
        let mut a = fast.compose(&tick, cols, rows);
        assert_eq!(a, whole.compose(&tick, cols, rows), "{level:?} tick {i}");
        let before = a.clone();
        let touched = fast
            .snow_frame(t_ms + 100, &mut a)
            .unwrap_or_else(|| panic!("{level:?} tick {i}: no snow frame"));
        let b = whole.compose_snowed(&tick, t_ms + 100, cols, rows);
        assert!(
            a == b,
            "{level:?} tick {i}: the snow frame is not the compose"
        );
        for row in 0..rows {
            for col in 0..cols {
                if before.get(col, row) != a.get(col, row) {
                    changed += 1;
                    assert!(touched.contains(&(col, row)), "{level:?} {i}: {col},{row}");
                }
            }
        }
        let mut sorted = touched.clone();
        sorted.sort_by_key(|&(col, row)| (row, col));
        sorted.dedup();
        assert_eq!(touched, sorted, "row-major, no repeats");
    }
    changed
}

fn nothing(_: u64, _: &mut Composer) {}

#[test]
fn a_snow_frame_is_the_whole_compose_at_every_level_over_fifty_ticks() {
    for level in FAST {
        let run = Run {
            size: (136, 40),
            ticks: 50,
            views: &|_| two(),
            prepare: &nothing,
        };
        assert!(compare(level, &run) > 100, "{level:?} moved nothing");
    }
}

#[test]
fn a_snow_frame_is_the_whole_compose_with_a_label_over_falling_snow() {
    let v = |_| {
        view(vec![
            session("s1", "api", blocked(40)),
            session("s2", "港web", Activity::Working),
            session("s3", "queue-worker-with-a-long-name", Activity::Working),
        ])
    };
    let run = Run {
        size: (136, 40),
        ticks: 30,
        views: &v,
        prepare: &|i, c| {
            c.select_lighthouse(i % 20 > 10);
            c.say_keeper((i % 14 > 6).then(|| "pick a ship with the arrow keys".to_owned()));
        },
    };
    for level in FAST {
        compare(level, &run);
    }
}

#[test]
fn a_snow_frame_is_the_whole_compose_while_a_ship_sails_out() {
    let v = |i| {
        if i < 10 {
            two()
        } else {
            view(vec![session("s1", "api", blocked(40))])
        }
    };
    let run = Run {
        size: (136, 40),
        ticks: 40,
        views: &v,
        prepare: &nothing,
    };
    compare(Snow::Heavy, &run);
}

#[test]
fn a_snow_frame_is_the_whole_compose_in_a_larger_window() {
    let run = Run {
        size: (204, 60),
        ticks: 12,
        views: &|_| two(),
        prepare: &nothing,
    };
    compare(Snow::ExtraHeavy, &run);
}

#[test]
fn there_is_no_snow_frame_for_a_snow_that_moves_with_the_ticks_or_before_a_compose() {
    let v = two();
    let tick = input(&v, None);
    let mut frame = Frame::new(136, 40, Cell::Covered);
    assert_eq!(Composer::new().snow_frame(T0 + 100, &mut frame), None);
    for level in [Snow::Today, Snow::Off, Snow::Light] {
        let mut c = Composer::new();
        c.set_snow(level);
        let mut a = c.compose(&tick, 136, 40);
        assert_eq!(c.snow_frame(T0 + 100, &mut a), None, "{level:?}");
    }
}

#[test]
fn there_is_no_snow_frame_for_a_frame_of_another_size_or_a_window_too_small() {
    let v = two();
    let tick = input(&v, None);
    let mut c = Composer::new();
    c.set_snow(Snow::Medium);
    let mut a = c.compose(&tick, 136, 40);
    let mut other = Frame::new(140, 40, Cell::Covered);
    assert_eq!(c.snow_frame(T0 + 100, &mut other), None);
    assert!(c.snow_frame(T0 + 100, &mut a).is_some());
    let mut small = c.compose(&tick, 100, 30);
    assert_eq!(c.snow_frame(T0 + 100, &mut small), None);
}

#[test]
fn the_snow_never_runs_backwards_and_a_repeated_moment_changes_nothing() {
    let v = two();
    let tick = input(&v, None);
    let mut c = Composer::new();
    c.set_snow(Snow::Heavy);
    let mut a = c.compose(&tick, 136, 40);
    c.snow_frame(T0 + 100, &mut a).unwrap();
    let shown = a.clone();
    assert_eq!(c.snow_frame(T0 + 100, &mut a), Some(vec![]));
    assert_eq!(c.snow_frame(T0 + 40, &mut a), Some(vec![]));
    assert_eq!(a, shown);
}

#[test]
fn a_ring_of_light_is_drawn_whole_not_as_a_snow_frame() {
    let v = two();
    let tick = input(&v, None);
    let mut c = Composer::new();
    c.set_snow(Snow::Medium);
    c.press_lighthouse(T0 - 100);
    let mut a = c.compose(&tick, 136, 40);
    assert_eq!(c.snow_frame(T0 + 100, &mut a), None);
    let later = ComposeInput {
        t_ms: T0 + 2_000,
        ..input(&v, None)
    };
    let mut a = c.compose(&later, 136, 40);
    assert!(c.snow_frame(T0 + 2_100, &mut a).is_some());
}
