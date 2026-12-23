//! Tests for which session files `sources` shows: the start rule, a removed file and a reused pid.

use super::*;

/// The pids of the sessions a poll lists.
pub(super) fn pids(snap: &Snapshot) -> BTreeSet<u32> {
    snap.sessions.iter().map(|f| f.pid).collect()
}

#[test]
fn a_file_started_more_than_ten_seconds_from_its_process_is_not_shown() {
    let r = rig();
    for (pid, id, early_ms) in [(11, "s1", 10_000), (12, "s2", 11_000)] {
        let text = format!(
            r#"{{"pid":{pid},"sessionId":"{id}","cwd":"{CWD}","startedAt":{}}}"#,
            STARTED_MS - early_ms
        );
        r.dir.write(&format!(".claude/sessions/{pid}.json"), &text);
        r.alive.borrow_mut().insert(pid);
    }
    let snap = r.sources(false).poll(NOW);
    assert_eq!(pids(&snap), BTreeSet::from([11]));
    let ids: Vec<&str> = snap
        .sessions
        .iter()
        .map(|s| s.session_id.as_str())
        .collect();
    assert_eq!(ids, ["s1"]);
}

#[test]
fn a_removed_file_hides_its_session_before_the_next_probe() {
    let r = rig();
    r.session(11, "s1", true);
    let mut s = r.sources(false);
    assert_eq!(s.poll(NOW).sessions.len(), 1);
    // The process lives on; only its file goes.
    fs::remove_file(r.paths.sessions_dir().join("11.json")).unwrap();
    let snap = s.poll(NOW + 1000);
    assert_eq!(r.calls.get(), 1);
    assert_eq!(snap.sessions.len(), 0);
}

#[test]
fn a_pid_taken_by_a_later_process_drops_its_session_at_the_next_probe() {
    let r = rig();
    r.session(11, "s1", true);
    let start = Rc::new(Cell::new(STARTED_MS / 1000));
    let seen = Rc::clone(&start);
    let probe: Probe =
        Box::new(move |pids, _| Some(pids.iter().map(|&p| (p, seen.get())).collect()));
    let mut s = Sources::new(
        r.paths.clone(),
        probe,
        false,
        Slow::new(r.paths.clone(), r.uid()),
    );
    assert_eq!(pids(&s.poll(NOW)), BTreeSet::from([11]));
    start.set(STARTED_MS / 1000 + 60);
    let snap = s.poll(NOW + 60_000);
    assert!(pids(&snap).is_empty());
    assert_eq!(snap.sessions.len(), 0);
}

#[test]
fn a_file_whose_process_is_gone_is_dead_unless_its_id_lives_under_another_pid() {
    let r = rig();
    r.session(11, "s1", true);
    r.session(12, "s2", true);
    r.session(13, "s2", false);
    let mut s = r.sources(false);
    r.alive.borrow_mut().remove(&11);
    let snap = s.poll(NOW);
    assert_eq!(snap.dead, BTreeSet::from(["s1".to_owned()]));
    assert_eq!(pids(&snap), BTreeSet::from([12]));
}
