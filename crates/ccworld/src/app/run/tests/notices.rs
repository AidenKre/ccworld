//! Tests for what the tick sends as notifications: failures, plan-limit words and the
//! notifications switch.

use super::*;

mod cut_off;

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
        hit_ms: START,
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

/// A `Term` that, while `unread`, refuses notifications as one that does not read does.
struct Unread {
    term: Term,
    unread: bool,
}

impl Terminal for Unread {
    fn size(&self) -> (u16, u16) {
        self.term.size()
    }
    fn caps(&self) -> Caps {
        self.term.caps()
    }
    fn poll_input(&mut self, timeout: Duration) -> Vec<Input> {
        self.term.poll_input(timeout)
    }
    fn present(&mut self, frame: &Frame) -> io::Result<()> {
        self.term.present(frame)
    }
    fn notify(&mut self, n: &Notification) -> io::Result<()> {
        if self.unread {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.term.notify(n)
    }
    fn focus_session(&mut self, pid: u32) {
        self.term.focus_session(pid);
    }
    fn request_focused(&mut self, pids: &[u32]) {
        self.term.request_focused(pids);
    }
    fn remote_status(&self) -> Option<String> {
        self.term.remote_status()
    }
    fn signalled(&self) -> Option<i32> {
        self.term.signalled()
    }
    fn keeping_up(&mut self) -> bool {
        !self.unread
    }
}

/// Ticks every `HOLD_MS` from `from` for `ticks` ticks.
fn pass(app: &mut App, src: &mut Sources, term: &mut Unread, from: u64, ticks: u64) {
    for n in 0..ticks {
        app.tick(src, term, from + n * HOLD_MS).unwrap();
    }
}

fn unread() -> (Rig, App, Sources, Unread) {
    let (r, mut app, mut src, term) = blocked();
    let mut term = Unread { term, unread: true };
    pass(&mut app, &mut src, &mut term, START + 1_000, 4);
    assert_eq!(term.term.fake.notes, Vec::<Notification>::new());
    assert_eq!(app.flash(START + 2_500), None);
    (r, app, src, term)
}

#[test]
fn a_notice_due_while_the_terminal_does_not_read_is_sent_once_when_it_reads_again() {
    let (_r, mut app, mut src, mut term) = unread();
    term.unread = false;
    pass(&mut app, &mut src, &mut term, START + 60_000, 6);
    let bodies: Vec<&str> = term
        .term
        .fake
        .notes
        .iter()
        .map(|n| n.body.as_str())
        .collect();
    assert_eq!(bodies, ["permission: Bash"]);
}

#[test]
fn a_notice_whose_session_no_longer_needs_the_person_is_never_sent() {
    let (r, mut app, mut src, mut term) = unread();
    r.ev("a", START + 5_000, "PostToolUse");
    pass(&mut app, &mut src, &mut term, START + 6_000, 2);
    assert_eq!(activity(&app, "a", START + 7_000), Activity::Working);
    term.unread = false;
    pass(&mut app, &mut src, &mut term, START + 60_000, 6);
    assert_eq!(term.term.fake.notes, Vec::<Notification>::new());
}

#[test]
fn a_session_that_asked_again_while_the_terminal_did_not_read_is_told_of_once() {
    let (r, mut app, mut src, mut term) = unread();
    r.ev("a", START + 5_000, "PostToolUse");
    pass(&mut app, &mut src, &mut term, START + 6_000, 2);
    r.ev("a", START + 7_000, "PermissionRequest");
    pass(&mut app, &mut src, &mut term, START + 8_000, 4);
    term.unread = false;
    pass(&mut app, &mut src, &mut term, START + 60_000, 6);
    assert_eq!(term.term.fake.notes.len(), 1);
}
