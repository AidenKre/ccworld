//! Tests for what `sources` does while the liveness probe fails.

use super::*;

/// Backdates `path` so that pruning finds it stale.
fn backdate(path: &Path) {
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1000))
        .unwrap();
}

#[test]
fn a_probe_that_fails_from_the_first_poll_spares_events_until_one_succeeds() {
    let r = rig();
    r.session(11, "s1", true);
    r.event("s1", "PermissionRequest", None);
    let events = r.paths.events_dir().join("s1.jsonl");
    backdate(&events);
    r.failing.set(true);
    let mut s = r.sources(false);
    s.poll(NOW);
    s.poll(NOW + 60_000);
    assert!(events.exists(), "pruned by an answer that was never given");
    // The probe works again and finds the session gone: now its stale events go.
    r.failing.set(false);
    r.alive.borrow_mut().clear();
    s.poll(NOW + 120_000);
    assert!(!events.exists(), "a dead session's stale events stayed");
}

#[test]
fn a_probe_that_keeps_failing_stops_showing_sessions_but_spares_their_events() {
    let r = rig();
    r.session(11, "s1", true);
    r.event("s1", "PermissionRequest", None);
    let events = r.paths.events_dir().join("s1.jsonl");
    backdate(&events);
    let mut s = r.sources(false);
    assert_eq!(pids(&s.poll(NOW)), BTreeSet::from([11]));
    r.failing.set(true);
    let mut shown = Vec::new();
    for i in 1..=PROBE_FAILURE_LIMIT {
        shown.push(s.poll(NOW + u64::from(i) * 60_000).sessions.len());
    }
    // Two failures keep the last answer; the third gives it up.
    assert_eq!(shown, [1, 1, 0]);
    assert!(
        events.exists(),
        "a session's file is on disk, so its events stay"
    );
    // One good answer ends the failing streak.
    r.failing.set(false);
    assert_eq!(pids(&s.poll(NOW + 600_000)), BTreeSet::from([11]));
}

#[test]
fn a_failing_probe_still_prunes_events_of_a_session_with_no_file() {
    let r = rig();
    r.session(11, "s1", true);
    r.event("s1", "Stop", None);
    r.event("gone", "Stop", None);
    let (kept, gone) = (
        r.paths.events_dir().join("s1.jsonl"),
        r.paths.events_dir().join("gone.jsonl"),
    );
    backdate(&kept);
    backdate(&gone);
    r.failing.set(true);
    let mut s = r.sources(false);
    for i in 0..=PROBE_FAILURE_LIMIT {
        s.poll(NOW + u64::from(i) * 60_000);
    }
    assert!(kept.exists());
    assert!(!gone.exists(), "pruning never resumed");
}
