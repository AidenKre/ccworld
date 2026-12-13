//! Tests for the kept listing of the transcripts and for a cycle that is given only part of it,
//! each inside its own `TempDir`.

use std::fs::{self, File};
use std::os::unix::fs::symlink;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::*;
use crate::claude::transcript::tree::ROUNDS;
use crate::testutil::TempDir;
use crate::tokens::ingest::tests::{T0, big, collector, line, text};
use crate::tokens::ingest::{Budget, Progress, Reach};

/// The look's own clock: far enough after the folders were made for them to count as settled.
fn now() -> u64 {
    let real = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    u64::try_from(real.as_millis()).unwrap() + 100_000
}

fn set_time(path: &Path, ms: u64) {
    File::open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_millis(ms))
        .unwrap();
}

fn append_to(path: &Path, more: &str) {
    crate::tokens::ingest::tests::append(path, more);
}

/// `(file name, session, subagent)` of each, in order.
fn kinds(files: &[FileMeta]) -> Vec<(String, String, bool)> {
    let mut v: Vec<_> = files
        .iter()
        .map(|f| {
            let name = f.path().file_name().unwrap().to_str().unwrap().to_owned();
            (name, f.session().to_owned(), f.subagent)
        })
        .collect();
    v.sort();
    v
}

#[test]
fn a_session_file_and_the_agent_files_below_its_folder_are_listed_with_their_sessions() {
    let dir = TempDir::new("lister-kinds");
    dir.write("p/s1.jsonl", "abc\n");
    dir.write("p/notes.txt", "x");
    dir.write("p/s2/subagents/agent-a.jsonl", "12345\n");
    dir.write("p/s2/subagents/agent-a.meta.json", "{}");
    dir.write("p/s2/subagents/workflows/run1/agent-b.jsonl", "x\n");
    dir.write("p/s2/other/agent-c.jsonl", "x\n");
    dir.write("p/s2/subagents/a/b/c/agent-d.jsonl", "x\n");
    let mut lister = Lister::new(dir.path().to_path_buf());
    let listing = lister.list(now(), false);
    assert!(!listing.whole);
    assert_eq!(listing.found, 3);
    assert_eq!(
        kinds(&listing.files),
        [
            ("agent-a.jsonl".to_owned(), "s2".to_owned(), true),
            ("agent-b.jsonl".to_owned(), "s2".to_owned(), true),
            ("s1.jsonl".to_owned(), "s1".to_owned(), false),
        ]
    );
    let by_hand = scan(dir.path());
    assert_eq!(kinds(&by_hand), kinds(&listing.files));
    let agent = listing
        .files
        .iter()
        .find(|f| f.path().ends_with("agent-a.jsonl"))
        .unwrap();
    assert_eq!(agent.len, 6);
    assert!(agent.born_ms <= agent.mtime_ms);
}

#[test]
fn a_look_after_the_first_offers_what_can_have_changed_and_counts_all() {
    let dir = TempDir::new("lister-partial");
    for n in 0..12 {
        let path = dir.write(&format!("p/old{n:02}.jsonl"), "x\n");
        set_time(&path, now() - 3_600_000);
    }
    let live = dir.write("p/live.jsonl", "x\n");
    let mut lister = Lister::new(dir.path().to_path_buf());
    let first = lister.list(now(), false);
    assert_eq!(first.files.len(), 13);
    assert!(!first.whole);
    let second = lister.list(now() + 1_000, false);
    assert_eq!(second.found, 13);
    assert!(second.files.iter().any(|f| f.path() == live));
    assert!(second.files.len() < 13);
    let whole = lister.list(now() + 2_000, true);
    assert!(whole.whole);
    assert_eq!(whole.files.len(), 13);
}

#[test]
fn room_for_every_file_is_kept_for_a_whole_look_only() {
    let dir = TempDir::new("lister-room");
    for n in 0..50 {
        let path = dir.write(&format!("p/s{n:02}.jsonl"), "x\n");
        set_time(&path, now() - 3_600_000);
    }
    let mut lister = Lister::new(dir.path().to_path_buf());
    lister.list(now(), false);
    let partial = lister.list(now() + 1_000, false);
    assert_eq!(partial.found, 50);
    assert!(
        partial.files.capacity() < 50,
        "{}",
        partial.files.capacity()
    );
    let whole = lister.list(now() + 2_000, true);
    assert_eq!(whole.files.len(), 50);
    assert_eq!(whole.files.capacity(), 50);
}

#[test]
fn a_new_file_is_offered_at_the_next_look() {
    let dir = TempDir::new("lister-new");
    let old = dir.write("p/old.jsonl", "x\n");
    set_time(&old, now() - 3_600_000);
    let mut lister = Lister::new(dir.path().to_path_buf());
    lister.list(now(), false);
    let fresh = dir.write("p/s9/subagents/agent-new.jsonl", "x\n");
    let next = lister.list(now() + 1_000, false);
    assert_eq!(next.found, 2);
    assert!(next.files.iter().any(|f| f.path() == fresh && f.subagent));
}

#[test]
fn the_files_that_are_gone_are_looked_for_when_one_went_when_asked_and_now_and_then() {
    let dir = TempDir::new("lister-prune-flag");
    let a = dir.write("p/a.jsonl", "x\n");
    dir.write("p/b.jsonl", "x\n");
    let mut lister = Lister::new(dir.path().to_path_buf());
    let t = now();
    assert!(lister.list(t, false).prune, "the first look");
    assert!(!lister.list(t + 1_000, false).prune);
    assert!(lister.list(t + 2_000, true).prune, "a whole look");
    assert!(!lister.list(t + 3_000, false).prune);
    fs::remove_file(&a).unwrap();
    let gone = lister.list(t + 4_000, false);
    assert!(gone.prune, "a file went");
    assert_eq!(gone.found, 1);
    assert!(!lister.list(t + 5_000, false).prune);
    assert!(!lister.list(t + 3_000 + PRUNE_MS, false).prune);
    assert!(
        lister.list(t + 4_000 + PRUNE_MS, false).prune,
        "after the longest between two"
    );
}

#[test]
fn a_quiet_tree_is_looked_at_by_a_share_of_its_files() {
    let dir = TempDir::new("lister-quiet");
    for n in 0..60 {
        let path = dir.write(&format!("p/s{n:02}.jsonl"), "x\n");
        set_time(&path, now() - 3_600_000);
    }
    let mut lister = Lister::new(dir.path().to_path_buf());
    lister.list(now(), false);
    let before = lister.tree.stats();
    for round in 1..=ROUNDS {
        lister.list(now() + 1_000 * u64::try_from(round).unwrap(), false);
    }
    assert_eq!(
        lister.tree.stats() - before,
        u64::try_from(2 * ROUNDS + 60).unwrap(),
        "two folders each look and every file once in a round"
    );
}

#[test]
fn a_project_that_is_a_link_is_listed_as_the_scan_lists_it_and_links_below_it_are_not() {
    let projects = TempDir::new("lister-links");
    let elsewhere = TempDir::new("lister-links-target");
    let s1 = elsewhere.write("s1.jsonl", "abc\n");
    elsewhere.write("s2/subagents/agent-a.jsonl", "12345\n");
    symlink(elsewhere.path(), projects.path().join("linked")).unwrap();
    let other = TempDir::new("lister-links-other");
    let outside_file = other.write("s7.jsonl", "x\n");
    other.write("s8/subagents/agent-b.jsonl", "x\n");
    projects.write("real/s3.jsonl", "x\n");
    symlink(&outside_file, projects.path().join("real/s7.jsonl")).unwrap();
    symlink(other.path().join("s8"), projects.path().join("real/s8")).unwrap();
    let mut lister = Lister::new(projects.path().to_path_buf());
    let listing = lister.list(now(), false);
    let wanted = [
        ("agent-a.jsonl".to_owned(), "s2".to_owned(), true),
        ("s1.jsonl".to_owned(), "s1".to_owned(), false),
        ("s3.jsonl".to_owned(), "s3".to_owned(), false),
    ];
    assert_eq!(kinds(&listing.files), wanted);
    assert_eq!(kinds(&scan(projects.path())), wanted);
    append_to(&s1, "more\n");
    let next = lister.list(now() + 1_000, false);
    assert!(
        next.files
            .iter()
            .any(|f| f.path().ends_with("s1.jsonl") && f.len == 9)
    );
}

#[test]
fn the_folder_it_lists_is_the_one_it_was_made_for() {
    let lister = Lister::new(PathBuf::from("/some/projects"));
    assert_eq!(lister.projects(), Path::new("/some/projects"));
}

#[test]
fn the_files_that_are_gone_are_looked_for_by_a_cycle_only_when_asked() {
    let dir = TempDir::new("lister-cycle-prune");
    let a = dir.write("p/a.jsonl", &text(&[line("m1", 5)]));
    dir.write("p/b.jsonl", &text(&[line("m2", 6)]));
    let mut c = collector();
    let all = scan(dir.path());
    assert_eq!(c.cycle(&all, &big(), T0, &|| 0).reach, Reach::Whole);
    fs::remove_file(&a).unwrap();
    let kept = c.cycle_of(&[], 2, false, &big(), T0, &|| 0);
    assert_eq!(kept.reach, Reach::Whole);
    assert_eq!(c.ledger().cursors().len(), 2);
    let pruned = c.cycle_of(&[], 2, true, &big(), T0, &|| 0);
    assert_eq!(pruned.reach, Reach::Pruned);
    assert_eq!(c.ledger().cursors().len(), 1);
}

#[test]
fn files_not_offered_count_as_read_and_a_cycle_that_stops_short_is_not_settled() {
    let dir = TempDir::new("lister-cycle-settled");
    dir.write("p/a.jsonl", &text(&[line("m1", 5)]));
    dir.write("p/b.jsonl", &text(&[line("m2", 6)]));
    let mut c = collector();
    let two = scan(dir.path());
    let tiny = Budget {
        bytes: 1,
        until_ms: u64::MAX,
    };
    let cut = c.cycle_of(&two, 10, false, &tiny, T0, &|| 0);
    assert_eq!(cut.reach, Reach::Partial);
    assert_eq!(cut.progress, Progress::Reading { done: 9, found: 10 });
    assert!(!c.settled);
    let rest = c.cycle_of(&two, 10, false, &big(), T0, &|| 0);
    assert_eq!(rest.progress, Progress::Ready);
    assert!(c.settled);
}

#[test]
fn files_in_one_folder_share_its_path_and_those_in_another_do_not() {
    let dir = TempDir::new("lister-share");
    dir.write("p/s1.jsonl", "a\n");
    dir.write("p/s2.jsonl", "b\n");
    dir.write("p/s3/subagents/agent-a.jsonl", "c\n");
    dir.write("p/s3/subagents/agent-b.jsonl", "d\n");
    let mut watcher = Lister::new(dir.path().to_path_buf());
    let first = watcher.list(now(), true).files;
    for files in [first, scan(dir.path())] {
        let folder = |name: &str| {
            let file = files.iter().find(|f| f.path().ends_with(name)).unwrap();
            std::ptr::from_ref(file.parts().0)
        };
        assert_eq!(folder("s1.jsonl"), folder("s2.jsonl"));
        assert_eq!(folder("agent-a.jsonl"), folder("agent-b.jsonl"));
        assert_ne!(folder("s1.jsonl"), folder("agent-a.jsonl"));
        let agent = files.iter().find(|f| f.path().ends_with("agent-b.jsonl"));
        assert_eq!(agent.unwrap().session(), "s3");
    }
}
