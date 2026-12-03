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

#[test]
fn an_unanswered_check_is_given_up_after_its_deadline() {
    let r = rig("run-giveup");
    r.session(61, "d");
    r.ev("d", START - 100, "Stop");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.tick(&mut src, &mut term, START).unwrap();
    app.tick(&mut src, &mut term, START + ASK_DEADLINE_MS - 1)
        .unwrap();
    assert_eq!(term.fake.focus_asks, [vec![61]]);
    app.tick(&mut src, &mut term, START + ASK_DEADLINE_MS)
        .unwrap();
    assert_eq!(term.fake.focus_asks, [vec![61], vec![61]]);
}

#[test]
fn given_up_checks_are_forgotten_after_a_minute() {
    let r = rig("run-forget");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    let kept = (vec![8], START + 1 - 60_000);
    app.asked = [(vec![7], START - 60_000), kept.clone()].into();
    app.tick(&mut src, &mut term, START).unwrap();
    assert_eq!(app.asked, [kept]);
}

#[test]
fn an_answer_after_the_give_up_is_not_credited_to_the_newer_checks_pids() {
    let r = rig("run-stale-answer");
    r.session(61, "d");
    r.session(41, "a");
    r.ev("d", START - 100, "Stop");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.tick(&mut src, &mut term, START).unwrap();
    r.ev("a", START + ASK_DEADLINE_MS - 100, "PermissionRequest");
    app.tick(&mut src, &mut term, START + ASK_DEADLINE_MS)
        .unwrap();
    assert_eq!(term.fake.focus_asks, [vec![61], vec![41, 61]]);
    let late = START + ASK_DEADLINE_MS + 100;
    app.handle(&Input::Focused { pids: vec![] }, &mut term, late);
    app.tick(&mut src, &mut term, late + 100).unwrap();
    assert_eq!(term.fake.notes, Vec::<Notification>::new());
    assert_eq!(app.held.len(), 1);
    app.handle(&Input::Focused { pids: vec![] }, &mut term, late + 150);
    app.tick(&mut src, &mut term, late + 200).unwrap();
    assert_eq!(term.fake.notes.len(), 1);
}
