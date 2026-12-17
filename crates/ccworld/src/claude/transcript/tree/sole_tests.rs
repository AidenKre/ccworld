//! Tests for a folder that wants no file and enters one folder only, which is looked at through
//! the folder below it.

use super::*;
use crate::testutil::TempDir;
use std::fs::File;
use std::time::Duration;

/// `<root>/<session>/agents/<name>.jsonl`: level 1 enters only `agents`, and level 2 wants files.
const RULES: Rules = Rules {
    file: |level, name| level == 2 && Path::new(name).extension().is_some_and(|e| e == "jsonl"),
    dir: |level, name| level == 0 || (level == 1 && name == "agents"),
    link: |_, _| false,
    sole: |level| (level == 1).then_some("agents"),
};

fn now() -> u64 {
    ms(SystemTime::now()).unwrap() + 100_000
}

fn all(_: u64) -> bool {
    true
}

fn set_time(path: &Path, ms_after_epoch: u64) {
    File::open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_millis(ms_after_epoch))
        .unwrap();
}

/// `sessions` sessions of `files` files each, all written an hour before `now()`.
fn quiet(tag: &str, sessions: usize, files: usize) -> TempDir {
    let dir = TempDir::new(tag);
    for s in 0..sessions {
        for f in 0..files {
            let path = dir.write(&format!("s{s:02}/agents/a{f:02}.jsonl"), "x");
            set_time(&path, now() - 3_600_000);
        }
    }
    dir
}

/// Calls the look made while `tree` went `looks` times over `dir` without any change.
fn quiet_cost(tree: &mut Tree, looks: usize) -> u64 {
    let before = tree.stats();
    for _ in 0..looks {
        assert!(!tree.look(now(), false, &all, &mut Vec::new()));
    }
    tree.stats() - before
}

#[test]
fn a_session_folder_is_not_looked_at_when_the_folder_below_it_is() {
    let (sessions, files) = (7, 5);
    let dir = quiet("sole-count", sessions, files);
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    tree.look(now(), false, &all, &mut Vec::new());
    assert_eq!(tree.count(), sessions * files);
    // A call on the root and on each `agents` folder at every look, and one on each file in its
    // share of a round: the session folders themselves cost none.
    let cold = u64::try_from(sessions * files).unwrap();
    assert_eq!(
        quiet_cost(&mut tree, ROUNDS),
        u64::try_from(ROUNDS * (1 + sessions)).unwrap() + cold
    );
}

#[test]
fn the_same_tree_costs_a_call_more_a_session_with_no_rule_for_it() {
    let (sessions, files) = (7, 5);
    let dir = quiet("sole-off", sessions, files);
    let rules = Rules {
        sole: |_| None,
        ..RULES
    };
    let mut tree = Tree::new(dir.path().to_path_buf(), rules);
    tree.look(now(), false, &all, &mut Vec::new());
    let cold = u64::try_from(sessions * files).unwrap();
    assert_eq!(
        quiet_cost(&mut tree, ROUNDS),
        u64::try_from(ROUNDS * (1 + 2 * sessions)).unwrap() + cold
    );
}

#[test]
fn a_file_made_below_is_found_at_the_next_look() {
    let dir = quiet("sole-new", 3, 4);
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    tree.look(now(), false, &all, &mut Vec::new());
    let made = dir.write("s01/agents/new.jsonl", "n");
    set_time(&made, now() - 3_600_000);
    set_time(&dir.path().join("s01/agents"), now() - 3_000);
    let mut out = Vec::new();
    assert!(!tree.look(now(), false, &all, &mut out));
    assert_eq!(out.len(), 1);
    assert!(out[0].path.ends_with("s01/agents/new.jsonl"));
    assert_eq!(tree.count(), 13);
}

#[test]
fn a_folder_below_that_goes_is_reported_at_the_next_look_even_when_empty() {
    let dir = TempDir::new("sole-empty");
    std::fs::create_dir_all(dir.path().join("s00/agents")).unwrap();
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    tree.look(now(), false, &all, &mut Vec::new());
    assert_eq!(tree.count(), 0);
    quiet_cost(&mut tree, 2);
    std::fs::remove_dir(dir.path().join("s00/agents")).unwrap();
    assert!(
        tree.look(now(), false, &all, &mut Vec::new()),
        "the folder that held nothing is gone, as a read of its parent says"
    );
    assert!(!tree.look(now(), false, &all, &mut Vec::new()));
    std::fs::create_dir(dir.path().join("s00/agents")).unwrap();
    let made = dir.write("s00/agents/back.jsonl", "b");
    set_time(&made, now() - 3_600_000);
    let mut out = Vec::new();
    tree.look(now(), false, &all, &mut out);
    assert_eq!(
        out.len(),
        1,
        "a folder made again is found at the next look"
    );
}

#[test]
fn a_session_removed_with_its_files_is_reported_at_the_next_look() {
    let dir = quiet("sole-gone", 3, 4);
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    tree.look(now(), false, &all, &mut Vec::new());
    std::fs::remove_dir_all(dir.path().join("s02")).unwrap();
    set_time(dir.path(), now() - 2_000_000);
    assert!(tree.look(now(), false, &all, &mut Vec::new()));
    assert_eq!(tree.count(), 8);
    assert!(!tree.look(now(), false, &all, &mut Vec::new()));
}

#[test]
fn the_folder_below_made_again_with_new_contents_is_read_again() {
    let dir = quiet("sole-replaced", 2, 3);
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    tree.look(now(), false, &all, &mut Vec::new());
    std::fs::remove_dir_all(dir.path().join("s00/agents")).unwrap();
    let made = dir.write("s00/agents/only.jsonl", "o");
    set_time(&made, now() - 3_600_000);
    set_time(&dir.path().join("s00/agents"), now() - 5_000);
    let mut out = Vec::new();
    assert!(tree.look(now(), false, &all, &mut out), "three files went");
    assert_eq!(out.len(), 1);
    assert_eq!(tree.count(), 4);
}

#[cfg(unix)]
#[test]
fn a_link_that_takes_the_place_of_the_folder_below_is_not_followed() {
    let dir = quiet("sole-link", 2, 3);
    let elsewhere = quiet("sole-link-target", 1, 3);
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    tree.look(now(), false, &all, &mut Vec::new());
    std::fs::remove_dir_all(dir.path().join("s01/agents")).unwrap();
    std::os::unix::fs::symlink(
        elsewhere.path().join("s00/agents"),
        dir.path().join("s01/agents"),
    )
    .unwrap();
    set_time(&dir.path().join("s01"), now() - 5_000);
    assert!(tree.look(now(), false, &all, &mut Vec::new()));
    assert_eq!(tree.count(), 3, "what the link leads to is not counted");
}

#[test]
fn a_session_changed_a_moment_ago_is_read_and_not_taken_for_settled() {
    let dir = TempDir::new("sole-settle");
    dir.write("s00/agents/a.jsonl", "x");
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    let soon = || ms(SystemTime::now()).unwrap();
    tree.look(soon(), false, &all, &mut Vec::new());
    let before = tree.stats();
    tree.look(soon(), false, &all, &mut Vec::new());
    // Each of the three folders asked for and read, and the file, written lately, asked for.
    assert_eq!(tree.stats() - before, 3 * 2 + 1);
}

#[test]
fn a_full_look_asks_for_and_reads_every_folder_on_the_way() {
    let (sessions, files) = (3, 4);
    let dir = quiet("sole-full", sessions, files);
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    tree.look(now(), false, &all, &mut Vec::new());
    let before = tree.stats();
    let mut out = Vec::new();
    tree.look(now(), true, &all, &mut out);
    assert_eq!(out.len(), sessions * files);
    let folders = 1 + 2 * sessions;
    assert_eq!(
        tree.stats() - before,
        u64::try_from(2 * folders + sessions * files).unwrap()
    );
}

#[test]
fn a_session_without_the_folder_is_looked_at_until_it_has_one() {
    let dir = TempDir::new("sole-none-yet");
    std::fs::create_dir(dir.path().join("s00")).unwrap();
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    tree.look(now(), false, &all, &mut Vec::new());
    // The root and the session, each asked for, at every look.
    assert_eq!(quiet_cost(&mut tree, 3), 3 * 2);
    let made = dir.write("s00/agents/a.jsonl", "n");
    set_time(&made, now() - 3_600_000);
    set_time(&dir.path().join("s00"), now() - 3_000);
    let mut out = Vec::new();
    tree.look(now(), false, &all, &mut out);
    assert_eq!(out.len(), 1);
}
