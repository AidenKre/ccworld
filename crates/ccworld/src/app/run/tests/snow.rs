//! Tests of the frames between ticks that move only the snow: when they fall due, that a
//! late one is dropped, that a key and a hidden tab are not held up by them, and that the
//! profiler counts them (docs/decisions/0123).

use super::usage::{fixture, history, snapshot};
use super::*;
use crate::profile::Counters;
use crate::tokens::ingest::Progress;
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
    for snow in [Some(Snow::Off), Some(Snow::Light)] {
        let term = played("snow-slow", snow, 50, |_| {});
        let mut want = vec![0];
        want.extend([200; 49]);
        assert_eq!(term.waits, want, "{snow:?}");
        assert_eq!(term.fake.frames.len(), 50);
    }
    for snow in [Snow::Normal, Snow::Heavy, Snow::ExtraHeavy] {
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
    let term = played("snow-late", Some(Snow::Normal), 3, |t| t.lag = vec![0, 150]);
    let at: Vec<u64> = term.presented_at.iter().map(|t| t - START).collect();
    assert_eq!(at, [0, 250, 350, 400], "{:?}", term.waits);
}

#[test]
fn a_late_snow_frame_is_drawn_before_the_tick_when_catching_up() {
    // The same overrun as above: the wait ends after the tick fell due. A benchmark on slow
    // timers asks for the owed frame to be drawn first, at its own moment.
    let r = rig("snow-catch-up");
    r.session(41, ID);
    let mut app = r.app().with_snow_catch_up();
    app.composer.set_snow(Snow::Normal);
    let (mut src, mut term) = (r.sources(), r.term());
    term.lag = vec![0, 150];
    r.run(&mut app, &mut src, &mut term, 3).unwrap();
    let late = played("snow-late-ref", Some(Snow::Normal), 3, |t| {
        t.lag = vec![0, 150];
    });
    assert_eq!(term.fake.frames.len(), late.fake.frames.len() + 1);
    assert_eq!(term.fake.touched.len(), late.fake.touched.len() + 1);
}

#[test]
fn a_snow_frame_not_yet_due_is_not_taken_early() {
    let mut owed = SnowFrames::default();
    owed.after_tick(1_000, true);
    assert_eq!(owed.take_late(1_099), None);
    assert_eq!(owed.take_late(1_100), Some(1_100));
    assert_eq!(owed.take_late(1_200), None);
}

#[test]
fn a_key_between_the_tick_and_its_snow_frame_is_drawn_at_once_and_delays_neither() {
    let term = played("snow-key", Some(Snow::Normal), 2, |t| {
        t.fake.inputs.push_back(vec![]);
        t.fake.inputs.push_back(vec![Input::Key(Key::Right)]);
    });
    let at: Vec<u64> = term.presented_at.iter().map(|t| t - START).collect();
    assert_eq!(at, [0, 50, 100, 200], "{:?}", term.waits);
}

#[test]
fn no_snow_frame_is_drawn_while_the_picture_is_out_of_sight() {
    let term = played("snow-hidden", Some(Snow::Normal), 3, |t| {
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
    assert_eq!(term.fake.touched.len(), 1, "a patch");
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
    app.composer.set_snow(Snow::Normal);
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

fn last_two(term: &Term) -> (&Frame, &Frame) {
    let n = term.fake.frames.len();
    (&term.fake.frames[n - 2], &term.fake.frames[n - 1])
}

fn cells_differing(a: &Frame, b: &Frame) -> Vec<(u16, u16)> {
    assert_eq!((a.cols(), a.rows()), (b.cols(), b.rows()));
    (0..a.rows())
        .flat_map(|row| (0..a.cols()).map(move |col| (col, row)))
        .filter(|&(col, row)| a.get(col, row) != b.get(col, row))
        .collect()
}

#[test]
fn a_resize_between_a_tick_and_its_snow_frame_falls_back_to_a_whole_compose() {
    let r = rig("snow-resize");
    r.session(41, ID);
    let mut app = r.app();
    app.composer.set_snow(Snow::Heavy);
    let (mut src, mut term) = (r.sources(), r.term());
    app.tick(&mut src, &mut term, START + 200).unwrap();
    term.fake.size = (160, 44);
    app.snow_frame(&mut term, START + 300).unwrap();
    assert_eq!(term.fake.frames.len(), 2);
    assert!(term.fake.touched.is_empty(), "a whole frame, not a patch");
    let drawn = &term.fake.frames[1];
    assert_eq!((drawn.cols(), drawn.rows()), (160, 44));
    // The whole compose at the same moment is the frame a key would have drawn.
    app.redraw(&mut term).unwrap();
    let (snow, whole) = last_two(&term);
    assert_eq!(snow, whole);
    // The next frame between ticks is a snow frame of the new size again.
    app.tick(&mut src, &mut term, START + 400).unwrap();
    app.snow_frame(&mut term, START + 500).unwrap();
    assert_eq!(term.fake.touched.len(), 1, "a patch of the new size");
    app.redraw(&mut term).unwrap();
    let (snow, whole) = last_two(&term);
    assert_eq!((snow.cols(), snow.rows()), (160, 44));
    assert_eq!(snow, whole);
}

/// Opens a box over the picture with `open`, finds the cells it covers as those that differ
/// from the same frame with it shut, and leaves the box open after a tick has drawn it.
fn box_cells(app: &mut App, src: &mut Sources, term: &mut Term, open: Key) -> Vec<(u16, u16)> {
    app.composer.set_snow(Snow::Heavy);
    app.tick(src, term, START).unwrap();
    app.handle(&Input::Key(open), term, START);
    app.redraw(term).unwrap();
    app.handle(&Input::Key(Key::Esc), term, START);
    app.redraw(term).unwrap();
    let (with, without) = last_two(term);
    let covered = cells_differing(with, without);
    assert!(
        covered.len() > 100,
        "the box covers cells: {}",
        covered.len()
    );
    app.handle(&Input::Key(open), term, START);
    app.redraw(term).unwrap();
    covered
}

/// Checks that with the box open no frame falls between two ticks, and that the ticks still
/// move the snow around the box and leave the box's cells as they were.
fn a_box_holds_the_snow_to_the_ticks(app: &mut App, src: &mut Sources, term: &mut Term, open: Key) {
    let covered = box_cells(app, src, term, open);
    assert!(!app.wants_snow_frames(term), "no snow frame behind a box");
    let (frames, touched) = (term.fake.frames.len(), term.fake.touched.len());
    app.snow_frame(term, START + 100).unwrap();
    assert_eq!(term.fake.frames.len(), frames, "a snow frame draws nothing");
    assert_eq!(term.fake.touched.len(), touched);
    app.tick(src, term, START + 200).unwrap();
    app.tick(src, term, START + 400).unwrap();
    let (before, after) = last_two(term);
    for &(col, row) in &covered {
        assert_eq!(before.get(col, row), after.get(col, row), "{col},{row}");
    }
    let moved = cells_differing(before, after);
    assert!(
        moved.len() > 20,
        "the snow moves with the tick: {}",
        moved.len()
    );
}

#[test]
fn the_frame_shown_is_kept_for_a_snow_frame_only_when_the_snow_is_fast() {
    for (snow, kept) in [
        (Snow::Off, false),
        (Snow::Light, false),
        (Snow::Normal, true),
        (Snow::Heavy, true),
        (Snow::ExtraHeavy, true),
    ] {
        let r = rig("snow-kept");
        r.session(41, ID);
        let mut app = r.app();
        app.composer.set_snow(snow);
        let (mut src, mut term) = (r.sources(), r.term());
        app.tick(&mut src, &mut term, START).unwrap();
        assert_eq!(app.shown.is_some(), kept, "{snow:?} after a tick");
        app.redraw(&mut term).unwrap();
        assert_eq!(app.shown.is_some(), kept, "{snow:?} after a key's frame");
    }
}

#[test]
fn a_box_that_is_shut_gives_the_snow_its_frames_between_ticks_back() {
    let r = rig("snow-box-shut");
    r.session(41, ID);
    r.hooks();
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.composer.set_snow(Snow::Heavy);
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(app.wants_snow_frames(&term));
    app.handle(&Input::Key(Key::Char('s')), &mut term, START);
    app.tick(&mut src, &mut term, START + 200).unwrap();
    assert!(app.settings_open());
    assert!(!app.wants_snow_frames(&term), "a box is open");
    assert!(app.shown.is_none(), "no frame with a box in it is kept");
    app.handle(&Input::Key(Key::Esc), &mut term, START + 200);
    app.tick(&mut src, &mut term, START + 400).unwrap();
    assert!(!app.settings_open());
    assert!(app.wants_snow_frames(&term));
    app.snow_frame(&mut term, START + 500).unwrap();
    assert_eq!(term.fake.touched.len(), 1, "a patch again");
}

#[test]
fn a_box_opened_between_a_tick_and_its_snow_frame_leaves_that_frame_undrawn() {
    let r = rig("snow-box-opened");
    r.session(41, ID);
    r.hooks();
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.composer.set_snow(Snow::Heavy);
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(app.shown.is_some());
    app.handle(&Input::Key(Key::Char('s')), &mut term, START);
    assert!(app.settings_open());
    app.snow_frame(&mut term, START + 100).unwrap();
    assert_eq!(term.fake.frames.len(), 1, "nothing drawn");
    assert!(term.fake.touched.is_empty(), "no patch either");
}

#[test]
fn with_a_box_open_the_loop_waits_for_nothing_but_the_tick() {
    let term = played("snow-box-loop", Some(Snow::Heavy), 4, |t| {
        t.fake.inputs.push_back(vec![Input::Key(Key::Char('s'))]);
    });
    assert_eq!(term.waits, [0, 200, 200, 200]);
    assert_eq!(term.fake.frames.len(), 4);
    assert!(term.fake.touched.is_empty(), "whole frames only");
}

#[test]
fn a_snow_frame_after_a_shrink_to_a_window_too_small_is_the_message_frame() {
    let r = rig("snow-too-small");
    r.session(41, ID);
    let mut app = r.app();
    app.composer.set_snow(Snow::Heavy);
    let (mut src, mut term) = (r.sources(), r.term());
    app.tick(&mut src, &mut term, START + 200).unwrap();
    term.fake.size = (100, 30);
    app.snow_frame(&mut term, START + 300).unwrap();
    assert!(term.fake.touched.is_empty(), "a whole frame, not a patch");
    assert_eq!(term.fake.frames.len(), 2);
    let drawn = term.fake.frames[1].clone();
    assert_eq!((drawn.cols(), drawn.rows()), (100, 30));
    assert_ne!(drawn, term.fake.frames[0]);
    app.redraw(&mut term).unwrap();
    let (snow, whole) = last_two(&term);
    assert_eq!(snow, whole);
}

#[test]
fn snow_behind_the_settings_screen_moves_at_the_tick_rate() {
    let r = rig("snow-settings-box");
    r.session(41, ID);
    r.hooks();
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    a_box_holds_the_snow_to_the_ticks(&mut app, &mut src, &mut term, Key::Char('s'));
    assert!(app.settings_open());
}

#[test]
fn snow_behind_the_token_table_moves_at_the_tick_rate() {
    let (r, mut app, send) = fixture("snow-token-box");
    send.send(snapshot(
        history(&[("a", "api", 5_000), ("gone", "old", 700)]),
        Progress::Ready,
    ))
    .unwrap();
    let (mut src, mut term) = (r.sources(), r.term());
    a_box_holds_the_snow_to_the_ticks(&mut app, &mut src, &mut term, Key::Char('u'));
    assert!(app.usage_open());
}

#[test]
fn over_50_frames_of_each_fast_snow_a_snow_frame_is_what_a_whole_compose_gives() {
    for snow in [Snow::Normal, Snow::Heavy, Snow::ExtraHeavy] {
        let r = rig("snow-equal");
        r.session(41, ID);
        let mut app = r.app();
        app.composer.set_snow(snow);
        let (mut src, mut term) = (r.sources(), r.term());
        term.fake.size = (136, 40);
        let mut moved = 0;
        for k in 0..50 {
            let at = START + 200 * k;
            app.tick(&mut src, &mut term, at).unwrap();
            app.snow_frame(&mut term, at + 100).unwrap();
            app.redraw(&mut term).unwrap();
            let n = term.fake.frames.len();
            let (tick, snowed, whole) = (
                &term.fake.frames[n - 3],
                &term.fake.frames[n - 2],
                &term.fake.frames[n - 1],
            );
            assert_eq!(
                term.fake.touched.len(),
                usize::try_from(k).unwrap() + 1,
                "{snow:?}: a patch"
            );
            assert_eq!(snowed, whole, "{snow:?}, tick {k}");
            moved += usize::from(tick != snowed);
        }
        assert!(
            moved >= 45,
            "the flakes moved between ticks: {moved} of 50, {snow:?}"
        );
    }
}

#[test]
fn a_snow_that_has_no_fast_layer_waits_for_nothing_but_the_tick() {
    // 20 ticks make 20 polls: the first at once, each other a whole tick (200 ms) long.
    for snow in [Snow::Off, Snow::Light] {
        let term = played("snow-waits", Some(snow), 20, |_| {});
        let mut want = vec![0];
        want.extend([200; 19]);
        assert_eq!(term.waits, want, "{snow:?}");
        assert_eq!(term.fake.frames.len(), 20, "{snow:?}");
    }
}
