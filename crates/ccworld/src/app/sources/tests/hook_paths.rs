//! A session's transcript path from its hooks, as the session moves on to another transcript.

use super::{NOW, Rig, TranscriptFacts, fs, model_of, rig};

#[test]
fn a_hook_path_not_written_yet_drops_the_one_held_before() {
    // Hunt seed 861227: a session started again in another directory names its new transcript
    // before the file exists; the old one must not keep being read.
    let r = rig();
    r.session(11, "s1", true);
    let old = r.paths.projects_dir().join("old/s1.jsonl");
    Rig::reply(&old, "old");
    let new = r.derived_transcript("s1");
    r.event("s1", "SessionStart", Some(old.to_str().unwrap()));
    r.event("s1", "SessionStart", Some(new.to_str().unwrap()));
    let mut s = r.sources(false);
    assert!(s.poll(NOW).transcripts.is_empty());
    assert_eq!(s.cache_sizes().0, 0);
    Rig::reply(&new, "new");
    assert_eq!(model_of(&s.poll(NOW + 1000), "s1").as_deref(), Some("new"));
}

#[test]
fn a_hook_path_without_a_path_keeps_the_one_held() {
    let r = rig();
    r.session(11, "s1", true);
    let odd = r.paths.projects_dir().join("custom/s1.jsonl");
    Rig::reply(&odd, "from-hook");
    r.event("s1", "SessionStart", Some(odd.to_str().unwrap()));
    r.event("s1", "Stop", None);
    let mut s = r.sources(false);
    assert_eq!(model_of(&s.poll(NOW), "s1").as_deref(), Some("from-hook"));
    assert_eq!(s.cache_sizes().0, 1);
}

#[test]
fn each_live_session_is_given_with_the_transcript_its_hook_named_or_else_the_one_followed() {
    let r = rig();
    r.session(11, "s1", true);
    r.session(12, "s2", true);
    r.session(13, "s3", true);
    r.session(14, "dead", false);
    let derived = r.derived_transcript("s1");
    Rig::reply(&derived, "one");
    let named = r.paths.projects_dir().join("custom/s2.jsonl");
    Rig::reply(&named, "two");
    r.event("s2", "SessionStart", Some(named.to_str().unwrap()));
    let mut s = r.sources(false);
    s.poll(NOW);
    let live = s.live_transcripts();
    let ids: Vec<&str> = live.keys().copied().collect();
    assert_eq!(ids, ["s1", "s2", "s3"]);
    assert_eq!(live["s1"], Some(derived.as_path()));
    assert_eq!(live["s2"], Some(named.canonicalize().unwrap().as_path()));
    assert_eq!(live["s3"], None, "nothing written yet");
    // Named anew while the old one is still followed: the new one is given.
    let moved = r.paths.projects_dir().join("custom/s1.jsonl");
    Rig::reply(&moved, "three");
    r.event("s1", "SessionStart", Some(moved.to_str().unwrap()));
    s.poll(NOW + 1000);
    let live = s.live_transcripts();
    assert_eq!(live["s1"], Some(moved.canonicalize().unwrap().as_path()));
}

#[test]
fn a_hook_naming_another_transcript_moves_the_reader_to_it() {
    let r = rig();
    r.session(11, "s1", true);
    Rig::reply(&r.derived_transcript("s1"), "old");
    let mut s = r.sources(false);
    assert_eq!(model_of(&s.poll(NOW), "s1").as_deref(), Some("old"));
    let moved = r.paths.projects_dir().join("moved/s1.jsonl");
    Rig::reply(&moved, "new");
    r.event("s1", "Start", Some(moved.to_str().unwrap()));
    assert_eq!(model_of(&s.poll(NOW + 1000), "s1").as_deref(), Some("new"));
    assert!(s.poll(NOW + 2000).transcripts.is_empty());
    assert_eq!(s.sizes().1, 1);
}

#[test]
fn a_move_to_a_transcript_that_says_nothing_clears_the_old_facts() {
    let r = rig();
    r.session(11, "s1", true);
    Rig::reply(&r.derived_transcript("s1"), "old");
    let mut s = r.sources(false);
    s.poll(NOW);
    let moved = r.paths.projects_dir().join("moved/s1.jsonl");
    Rig::append(&moved, "{}");
    r.event("s1", "Start", Some(moved.to_str().unwrap()));
    let snap = s.poll(NOW + 1000);
    assert_eq!(
        snap.transcripts.get("s1"),
        Some(&TranscriptFacts::default())
    );
}

#[cfg(unix)]
#[test]
fn a_hook_spelling_the_followed_file_another_way_does_not_reopen_it() {
    let r = rig();
    r.session(11, "s1", true);
    let elsewhere = r.dir.path().join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::create_dir_all(&r.paths.claude_dir).unwrap();
    std::os::unix::fs::symlink(&elsewhere, r.paths.projects_dir()).unwrap();
    let followed = r.derived_transcript("s1");
    Rig::reply(&followed, "m1");
    let mut s = r.sources(false);
    s.poll(NOW);
    let real = followed.canonicalize().unwrap();
    assert_ne!(real, followed);
    r.event("s1", "Start", Some(real.to_str().unwrap()));
    assert!(s.poll(NOW + 1000).transcripts.is_empty());
    assert_eq!(s.live_transcripts()["s1"], Some(followed.as_path()));
}
