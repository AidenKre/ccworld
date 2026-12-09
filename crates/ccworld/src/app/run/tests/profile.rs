//! Tests that a tick records its timing, what the terminal wrote and the workflow for the
//! profiler, that it does nothing of the kind while the profiler is off, and that the frames
//! drawn are the same either way.

use super::*;
use crate::profile::Counters;
use std::sync::Arc;

const ID: &str = "tkxk8m01-0000-4000-8000-000000000001";

fn session(r: &Rig) {
    r.session(51, ID);
}

fn ticks(r: &Rig, app: &mut App) -> Term {
    let mut src = r.sources();
    let mut term = r.term();
    for k in 0..4 {
        app.tick(&mut src, &mut term, START + 200 + k * 200)
            .unwrap();
    }
    term
}

#[test]
fn each_tick_adds_a_frame_with_its_phases_the_terminals_writing_and_the_workflow() {
    let r = rig("run-profile");
    session(&r);
    let counters = Arc::new(Counters::new());
    let mut app = r.app().with_profile(Arc::clone(&counters));
    ticks(&r, &mut app);
    let got = counters.take();
    assert_eq!(got.frames, 4);
    assert_eq!((got.bytes, got.cells), (4 * 700, 4 * 9));
    assert!(got.phase_sum[2] > 0, "composing took no time: {got:?}");
    assert!(got.frame_max > 0);
    let counted: u64 = got.frame_buckets.iter().map(|(_, n)| n).sum();
    assert_eq!(counted, 4);
    let ctx = got.context;
    assert_eq!((ctx.ships, ctx.working, ctx.waiting), (1, 1, 0));
    assert_eq!((ctx.cols, ctx.rows, ctx.zoom), (200, 40, 1));
    assert_eq!(ctx.selected, 1);
    assert!(!ctx.keeper);
}

#[test]
fn the_frames_drawn_are_the_same_with_the_profiler_on_and_off() {
    let r = rig("run-profile-same");
    session(&r);
    let mut off = r.app();
    let mut on = r.app().with_profile(Arc::new(Counters::new()));
    let (plain, profiled) = (ticks(&r, &mut off), ticks(&r, &mut on));
    assert_eq!(plain.fake.frames.len(), 4);
    assert_eq!(plain.fake.frames, profiled.fake.frames);
}
