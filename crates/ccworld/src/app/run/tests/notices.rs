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
