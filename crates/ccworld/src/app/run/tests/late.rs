//! Tests for what arrives out of step: a wall clock that jumps either way, and a focus answer
//! that comes long after its check.

use super::*;

#[test]
fn a_clock_that_steps_back_never_makes_the_loop_wait_longer_than_a_tick() {
    let r = rig("run-back");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    term.lag = vec![0, -10_000];
    r.run(&mut app, &mut src, &mut term, 3).unwrap();
    assert_eq!(term.presented_at, [START, START - 9_800, START - 9_600]);
    assert!(term.waits.iter().all(|&w| w <= TICK_MS), "{:?}", term.waits);
}

#[test]
fn a_tick_exactly_one_late_keeps_the_count_and_catches_up_at_once() {
    let r = rig("run-late");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    term.lag = vec![0, 200];
    r.run(&mut app, &mut src, &mut term, 4).unwrap();
    let want = [START, START + 400, START + 400, START + 600];
    assert_eq!(term.presented_at, want);
}

#[test]
fn a_clock_that_jumps_forward_gives_no_burst_of_catch_up_ticks() {
    let r = rig("run-ahead");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    term.lag = vec![0, 10_000];
    r.run(&mut app, &mut src, &mut term, 3).unwrap();
    let want = [START, START + 10_200, START + 10_400];
    assert_eq!(term.presented_at, want);
}

#[test]
fn a_late_focus_answer_is_credited_only_to_its_own_check() {
    let r = rig("run-late-answer");
    r.session(61, "d");
    r.session(41, "a");
    r.ev("d", START + 100, "Stop");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.tick(&mut src, &mut term, START + 200).unwrap();
    assert_eq!(term.fake.focus_asks, [vec![61]]);
    r.ev("a", START + 1_300, "PermissionRequest");
    app.tick(&mut src, &mut term, START + 1_400).unwrap();
    assert_eq!(app.held.len(), 1);
    assert_eq!(term.fake.focus_asks.len(), 1);
    app.handle(&Input::Focused { pids: vec![] }, &mut term, START + 1_500);
    app.tick(&mut src, &mut term, START + 1_600).unwrap();
    assert_eq!(term.fake.notes, Vec::<Notification>::new());
    assert_eq!(app.held.len(), 1);
    assert_eq!(term.fake.focus_asks, [vec![61], vec![41, 61]]);
    app.tick(&mut src, &mut term, START + 1_400 + HOLD_MS)
        .unwrap();
    assert_eq!(term.fake.notes.len(), 1);
}

#[test]
fn a_held_notice_without_a_window_is_sent_at_once() {
    let r = rig("run-nopid");
    let mut app = r.app();
    app.held = vec![held(None, 1, START), held(Some(5), 2, START)];
    let sent = app.hold(Vec::new(), &BTreeSet::new(), START);
    assert_eq!(sent, [held(None, 1, START).0]);
    assert_eq!(app.held, [held(Some(5), 2, START)]);
}
