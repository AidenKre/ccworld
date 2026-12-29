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

/// Cells that differ between the last two frames the terminal was given.
fn changed_last(term: &Term) -> usize {
    let [.., a, b] = term.fake.frames.as_slice() else {
        panic!("fewer than two frames");
    };
    a.cells().zip(b.cells()).filter(|(x, y)| x != y).count()
}

/// Ticks to a settled frame a minute in, steps the clock back by `back_ms`, then ticks on for
/// six seconds. Returns the cells the step changed and the most any later tick changed.
fn step_back(back_ms: u64) -> (usize, usize) {
    let r = rig("run-sea-back");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    let base = START + 60_000;
    for k in 0..8 {
        app.tick(&mut src, &mut term, base + k * 200).unwrap();
    }
    let back = base + 8 * 200 - back_ms;
    app.tick(&mut src, &mut term, back).unwrap();
    let stepped = changed_last(&term);
    let mut later = 0;
    for k in 1..30 {
        app.tick(&mut src, &mut term, back + k * 200).unwrap();
        later = later.max(changed_last(&term));
    }
    (stepped, later)
}

#[test]
fn a_backward_clock_step_does_not_repaint_the_sea() {
    // CONSTRAINTS rule 6: at most 10% of the 200 x 40 cells per ambient frame.
    for back_ms in [3, 40, 6_000, 8_000, 44_000] {
        let (stepped, _) = step_back(back_ms);
        assert!(stepped <= 800, "back {back_ms} ms: {stepped} cells changed");
    }
}

#[test]
fn a_backward_step_of_hours_neither_repaints_nor_freezes_the_sea() {
    let (stepped, later) = step_back(5 * 3_600_000);
    assert!(stepped <= 800, "{stepped} cells changed");
    // The sea moves on within one step of the sea's own clock.
    assert!(later > 0, "the sea froze");
}

#[test]
fn only_a_finished_turn_not_yet_looked_at_is_asked_about() {
    let ended = |agents, seen| Activity::Background {
        since_ms: 1,
        agents,
        tasks: 1,
        seen,
    };
    assert!(crate::app::run::is_over(&Activity::Done { since_ms: 1 }));
    assert!(crate::app::run::is_over(&ended(0, false)));
    assert!(!crate::app::run::is_over(&ended(1, false)));
    assert!(!crate::app::run::is_over(&ended(0, true)));
}
