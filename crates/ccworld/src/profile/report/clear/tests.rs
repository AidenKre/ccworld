//! Tests for what a clear would delete: only regular files named like run files.

use super::*;
use crate::testutil::TempDir;
use std::os::unix::fs::symlink;

#[test]
fn only_files_named_like_runs_are_listed_with_their_sizes() {
    let dir = TempDir::new("clear-list");
    dir.write("profile/run-0000000001.jsonl", "12345");
    dir.write("profile/run-0000000002.jsonl", "123");
    dir.write("profile/notes.txt", "keep");
    dir.write("profile/run-0000000003.jsonl.tmp", "keep");
    dir.write("profile/run-x.jsonl", "keep");
    std::fs::create_dir(dir.path().join("profile/run-0000000004.jsonl")).unwrap();
    symlink("notes.txt", dir.path().join("profile/run-0000000005.jsonl")).unwrap();
    let doomed = doomed(&dir.path().join("profile"));
    let names: Vec<_> = doomed
        .files
        .iter()
        .map(|f| f.file_name().unwrap().to_str().unwrap().to_string())
        .collect();
    assert_eq!(names, ["run-0000000001.jsonl", "run-0000000002.jsonl"]);
    assert_eq!(doomed.bytes, 8);
}

#[test]
fn a_missing_directory_has_nothing_to_delete() {
    let dir = TempDir::new("clear-none");
    assert_eq!(doomed(&dir.path().join("profile")), Doomed::default());
}

#[test]
fn removing_deletes_the_listed_files_and_counts_them() {
    let dir = TempDir::new("clear-remove");
    dir.write("profile/run-0000000001.jsonl", "a");
    dir.write("profile/run-0000000002.jsonl", "b");
    dir.write("profile/other", "c");
    let profile = dir.path().join("profile");
    let list = doomed(&profile);
    assert_eq!(remove(&list), 2);
    assert!(!profile.join("run-0000000001.jsonl").exists());
    assert!(profile.join("other").exists());
    // Already gone: nothing is removed and nothing fails.
    assert_eq!(remove(&list), 0);
}
