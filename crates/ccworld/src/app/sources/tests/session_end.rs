//! Tests that a session's end shows as soon as its pid file is gone, not at the next 1 s read.

use super::*;

/// Removes the pid file of `pid` while the probe still finds the process, as Claude Code does
/// on its way out.
fn remove_file_only(r: &Rig, pid: u32) {
    fs::remove_file(r.paths.sessions_dir().join(format!("{pid}.json"))).unwrap();
}

#[test]
fn a_session_end_whose_file_is_gone_ends_the_session_in_the_same_poll() {
    let r = rig();
    r.session(11, "s1", true);
    // The session's event file is already followed, as its `SessionStart` line makes it.
    r.event("s1", "SessionStart", None);
    let mut s = r.sources(false);
    assert_eq!(s.poll(NOW).sessions.len(), 1);
    remove_file_only(&r, 11);
    r.event("s1", "SessionEnd", None);
    assert_eq!(s.poll(NOW + 200).sessions.len(), 0);
}

#[test]
fn a_session_end_reads_the_directory_again_for_three_polls() {
    let r = rig();
    r.session(11, "s1", true);
    // The session's event file is already followed, as its `SessionStart` line makes it.
    r.event("s1", "SessionStart", None);
    let mut s = r.sources(false);
    s.poll(NOW);
    r.event("s1", "SessionEnd", None);
    assert_eq!(s.poll(NOW + 200).sessions.len(), 1, "file still there");
    remove_file_only(&r, 11);
    assert_eq!(s.poll(NOW + 400).sessions.len(), 0, "the next poll reads");
    r.session(12, "s2", true);
    s.poll(NOW + 600);
    s.poll(NOW + 800);
    r.session(13, "s3", true);
    let ids = |snap: Snapshot| -> Vec<String> {
        snap.sessions.into_iter().map(|f| f.session_id).collect()
    };
    assert_eq!(
        ids(s.poll(NOW + 1000)),
        ["s2"],
        "three polls read, then the 1 s rule"
    );
    assert_eq!(ids(s.poll(NOW + 1800)), ["s2", "s3"]);
}
