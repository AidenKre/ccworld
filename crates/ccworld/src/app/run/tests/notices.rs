//! Tests for what the tick sends as notifications: failures, plan-limit words and the
//! notifications switch.

use super::*;

#[test]
fn only_the_first_failed_notification_raises_a_flash() {
    let r = rig("run-nonote");
    r.hooks();
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    term.fail_notify = true;
    app.held = vec![held(Some(999), 1, START - HOLD_MS)];
    app.tick(&mut src, &mut term, START).unwrap();
    let text = "could not send a notification: ";
    let flash = app.flash(START).unwrap_or_default().to_owned();
    assert!(flash.starts_with(text), "{flash}");
    assert!(row0(&term.fake.frames[0]).contains(text));
    app.held = vec![held(Some(999), 2, START)];
    app.tick(&mut src, &mut term, START + HOLD_MS).unwrap();
    assert_eq!(app.flash(START + FLASH_MS), None);
    assert_eq!(term.fake.notes, Vec::<Notification>::new());
}

#[test]
fn a_plan_limit_notice_names_the_reset_against_the_tick_time() {
    let r = rig("run-limit");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    let (mut notice, at) = held(Some(999), 1, START - HOLD_MS);
    // START is 22:13:20 UTC, so a reset an hour later falls on the same day.
    notice.kind = NoticeKind::PlanLimit(PlanLimit {
        window: "5h".to_owned(),
        resets_at_s: START / 1000 + 3_600,
    });
    app.held = vec![(notice, at)];
    app.tick(&mut src, &mut term, START).unwrap();
    let bodies: Vec<&str> = term.fake.notes.iter().map(|n| n.body.as_str()).collect();
    assert_eq!(bodies, ["resets 23:13"]);
}

/// A busy session "a" whose permission request is stamped `ahead` ms after the tick that reads it.
fn asked_ahead_of_the_clock(ahead: u64) -> App {
    let r = rig("run-ahead");
    r.session(41, "a");
    r.ev("a", START + 200 + ahead, "PermissionRequest");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.tick(&mut src, &mut term, START + 200).unwrap();
    app
}

#[test]
fn an_event_stamped_a_tick_ahead_of_the_clock_still_notifies() {
    // A hook can write just after the tick read the clock.
    assert_eq!(asked_ahead_of_the_clock(TICK_MS).held.len(), 1);
}

#[test]
fn an_event_stamped_further_ahead_of_the_clock_is_replay_and_notifies_nothing() {
    // The wall clock stepped back after the hook wrote: the stamp is from before the step.
    assert_eq!(asked_ahead_of_the_clock(TICK_MS + 1).held, Vec::new());
}
