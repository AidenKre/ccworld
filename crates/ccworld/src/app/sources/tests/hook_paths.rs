//! A session's transcript path from its hooks, as the session moves on to another transcript.

use super::{NOW, Rig, model_of, rig};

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
