//! Tests of the frames between ticks that move only the snow: when they fall due, that a
//! late one is dropped, that a key and a hidden tab are not held up by them, and that the
//! profiler counts them (docs/decisions/0122).

use super::*;
use crate::profile::Counters;
use crate::world::snowfall::Snow;
use std::sync::Arc;

const ID: &str = "snow9f2k-0000-4000-8000-000000000001";

/// Runs `ticks` ticks of an app told `snow` on a terminal `shape` has set up; returns the
/// terminal.
fn played(name: &str, snow: Option<Snow>, ticks: u64, shape: impl FnOnce(&mut Term)) -> Term {
    let r = rig(name);
    r.session(41, ID);
    let mut app = r.app();
    if let Some(snow) = snow {
        app.composer.set_snow(snow);
    }
    let (mut src, mut term) = (r.sources(), r.term());
    shape(&mut term);
    r.run(&mut app, &mut src, &mut term, ticks).unwrap();
    term
}

#[test]
fn a_snow_with_a_fast_layer_has_a_frame_100_ms_after_each_tick_and_the_others_have_none() {
    for snow in [Some(Snow::Today), Some(Snow::Off), Some(Snow::Light), None] {
        let term = played("snow-slow", snow, 50, |_| {});
        let mut want = vec![0];
        want.extend([200; 49]);
        assert_eq!(term.waits, want, "{snow:?}");
        assert_eq!(term.fake.frames.len(), 50);
    }
    for snow in [Snow::Medium, Snow::Heavy, Snow::ExtraHeavy] {
        let term = played("snow-fast", Some(snow), 4, |_| {});
        assert_eq!(term.waits, [0, 100, 100, 100, 100, 100, 100], "{snow:?}");
        let at: Vec<u64> = term.presented_at.iter().map(|t| t - START).collect();
        assert_eq!(at, [0, 100, 200, 300, 400, 500, 600], "{snow:?}");
    }
}

#[test]
fn a_snow_frame_changes_the_flakes_and_nothing_else() {
    let term = played("snow-moves", Some(Snow::Heavy), 3, |_| {});
    let frames = &term.fake.frames;
    let differing = |a: &Frame, b: &Frame| {
        (0..a.rows())
            .flat_map(|row| (0..a.cols()).map(move |col| (col, row)))
            .filter(|&(col, row)| a.get(col, row) != b.get(col, row))
            .count()
    };
    let (snow, tick) = (
        differing(&frames[0], &frames[1]),
        differing(&frames[1], &frames[2]),
    );
    assert!(snow > 50, "the flakes moved: {snow}");
    assert!(
        tick > snow,
        "a tick moves the sea too: {tick} against {snow}"
    );
}

#[test]
fn a_snow_frame_that_is_late_when_the_next_tick_is_due_is_dropped() {
    // The wait for the snow frame overruns by 150 ms and ends after the tick fell due: the tick
    // is drawn, the late frame is not, and the next one follows the tick.
    let term = played("snow-late", Some(Snow::Medium), 3, |t| t.lag = vec![0, 150]);
    let at: Vec<u64> = term.presented_at.iter().map(|t| t - START).collect();
    assert_eq!(at, [0, 250, 350, 400], "{:?}", term.waits);
}

#[test]
fn a_key_between_the_tick_and_its_snow_frame_is_drawn_at_once_and_delays_neither() {
    let term = played("snow-key", Some(Snow::Medium), 2, |t| {
        t.fake.inputs.push_back(vec![]);
        t.fake.inputs.push_back(vec![Input::Key(Key::Right)]);
    });
    let at: Vec<u64> = term.presented_at.iter().map(|t| t - START).collect();
    assert_eq!(at, [0, 50, 100, 200], "{:?}", term.waits);
}

#[test]
fn no_snow_frame_is_drawn_while_the_picture_is_out_of_sight() {
    let term = played("snow-hidden", Some(Snow::Medium), 3, |t| {
        t.fake.inputs.push_back(vec![]);
        t.fake
            .inputs
            .push_back(vec![Input::FocusLost, Input::Visibility { hidden: true }]);
    });
    let at: Vec<u64> = term.presented_at.iter().map(|t| t - START).collect();
    assert_eq!(at, [0], "{:?}", term.waits);
}

#[test]
fn the_profiler_counts_a_snow_frame_as_a_frame_with_its_own_times() {
    let r = rig("snow-profile");
    r.session(41, ID);
    let counters = Arc::new(Counters::new());
    let mut app = r.app().with_profile(Arc::clone(&counters));
    app.composer.set_snow(Snow::Heavy);
    let (mut src, mut term) = (r.sources(), r.term());
    app.tick(&mut src, &mut term, START + 200).unwrap();
    let tick = counters.take();
    assert_eq!(tick.frames, 1);
    app.snow_frame(&mut term, START + 300).unwrap();
    let snow = counters.take();
    assert_eq!((snow.frames, snow.bytes, snow.cells), (1, 700, 9));
    assert!(snow.phase_sum[2] > 0, "the flakes took no time: {snow:?}");
    assert_eq!(
        (snow.phase_sum[0], snow.phase_sum[1]),
        (0, 0),
        "no poll, no notice"
    );
    assert_eq!(term.fake.frames.len(), 2);
}

#[test]
fn a_snow_frame_never_moves_the_moment_of_the_tick_or_the_snow_back() {
    let r = rig("snow-clock");
    r.session(41, ID);
    let mut app = r.app();
    app.composer.set_snow(Snow::Medium);
    let (mut src, mut term) = (r.sources(), r.term());
    app.tick(&mut src, &mut term, START + 200).unwrap();
    let (anim, at) = (app.anim_ms, app.anim_at_ms);
    app.snow_frame(&mut term, START + 300).unwrap();
    assert_eq!((app.anim_ms, app.anim_at_ms), (anim, at));
    let shown = app.snow_ms;
    assert_eq!(shown, anim + 100);
    // A frame drawn by a key keeps the snow where it was; an earlier moment draws nothing new.
    app.redraw(&mut term).unwrap();
    assert_eq!(app.snow_ms, shown);
    app.snow_frame(&mut term, START + 250).unwrap();
    assert_eq!(app.snow_ms, shown);
}
