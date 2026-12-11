//! Tests for what reading transcripts keeps of record 0090: the repository of each session's
//! working directory, and the size it started at when a copy of its replies is read later.
//! On transcripts written by hand in temporary directories.

use std::fs;
use std::path::Path;

use super::tests::{append, big, collector, cycle, text};
use super::*;
use crate::testutil::TempDir;
use crate::tokens::Start;

/// A time far after every file below.
const LATE: u64 = super::tests::T0 + 10 * KEEP_MS;

/// One assistant line of reply `id` written in `cwd`, with the given input, cache write and
/// cache read.
fn at(id: &str, cwd: &Path, kinds: (u64, u64, u64)) -> String {
    let (input, write, read) = kinds;
    format!(
        r#"{{"type":"assistant","cwd":"{}","timestamp":"2026-01-02T03:04:05.000Z","message":{{"id":"{id}","usage":{{"input_tokens":{input},"cache_creation_input_tokens":{write},"cache_read_input_tokens":{read},"output_tokens":1}}}}}}"#,
        cwd.display()
    )
}

fn repo_of(c: &Collector, session: &str) -> String {
    c.history().sessions[session].repo.clone()
}

#[test]
fn each_kind_of_working_directory_gives_its_repository_name_or_none() {
    let tmp = TempDir::outside_repositories("ing-repo");
    let root = tmp.path();
    let plain = root.join("fleet");
    fs::create_dir_all(plain.join(".git")).unwrap();
    let admin = plain.join(".git/worktrees/w");
    let linked = root.join("elsewhere/wt");
    let bare = root.join("none");
    let dangling = root.join("dangling");
    for dir in [&admin, &linked, &bare, &dangling] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(
        linked.join(".git"),
        format!("gitdir: {}\n", admin.display()),
    )
    .unwrap();
    fs::write(dangling.join(".git"), "gitdir: /no/such/place\n").unwrap();
    let cases = [
        ("plain", plain),
        ("linked", linked),
        ("none", bare),
        ("dangling", dangling),
        ("deleted", root.join("deleted")),
    ];
    for (i, (name, cwd)) in cases.iter().enumerate() {
        tmp.write(
            &format!("p/a/{name}.jsonl"),
            &text(&[at(&format!("m{i}"), cwd, (1, 2, 30))]),
        );
    }
    let mut c = collector();
    cycle(&mut c, &root.join("p"), &big(), LATE);
    let found: Vec<String> = cases.iter().map(|(n, _)| repo_of(&c, n)).collect();
    assert_eq!(found, ["fleet", "fleet", "", "", ""]);
}

#[test]
fn a_directory_is_looked_in_once_and_a_new_one_is_looked_in_again() {
    let tmp = TempDir::outside_repositories("ing-repo-once");
    let root = tmp.path();
    let (first, second) = (root.join("one"), root.join("two"));
    fs::create_dir_all(&first).unwrap();
    fs::create_dir_all(second.join(".git")).unwrap();
    let file = tmp.write("p/a/s1.jsonl", &text(&[at("m1", &first, (1, 2, 30))]));
    let mut c = collector();
    cycle(&mut c, &root.join("p"), &big(), LATE);
    assert_eq!(repo_of(&c, "s1"), "");
    // A repository made in the directory is not seen again: it was looked in already.
    fs::create_dir_all(first.join(".git")).unwrap();
    append(&file, &text(&[at("m2", &first, (1, 2, 30))]));
    cycle(&mut c, &root.join("p"), &big(), LATE);
    assert_eq!(repo_of(&c, "s1"), "");
    append(&file, &text(&[at("m3", &second, (1, 2, 30))]));
    cycle(&mut c, &root.join("p"), &big(), LATE);
    assert_eq!(repo_of(&c, "s1"), "two");
    // A later directory that holds none leaves the name found.
    let nowhere = root.join("gone");
    append(&file, &text(&[at("m4", &nowhere, (1, 2, 30))]));
    cycle(&mut c, &root.join("p"), &big(), LATE);
    assert_eq!(repo_of(&c, "s1"), "two");
}

#[test]
fn a_reply_already_counted_elsewhere_does_not_look_for_a_repository() {
    let tmp = TempDir::outside_repositories("ing-repo-copy");
    let root = tmp.path();
    let repo = root.join("fleet");
    fs::create_dir_all(repo.join(".git")).unwrap();
    tmp.write("p/a/orig.jsonl", &text(&[at("m1", root, (1, 2, 30))]));
    std::thread::sleep(std::time::Duration::from_millis(20));
    tmp.write("p/a/copy.jsonl", &text(&[at("m1", &repo, (1, 2, 30))]));
    let mut c = collector();
    cycle(&mut c, &root.join("p"), &big(), LATE);
    assert_eq!(repo_of(&c, "orig"), "");
    assert!(!c.history().sessions.contains_key("copy"));
}

#[test]
fn the_size_is_the_first_reply_and_a_copy_read_later_does_not_move_it() {
    let tmp = TempDir::new("ing-start");
    let root = tmp.path();
    let orig = tmp.write(
        "p/a/s1.jsonl",
        &text(&[at("m1", root, (1, 2, 30)), at("m2", root, (5, 5, 500))]),
    );
    let mut c = collector();
    cycle(&mut c, &root.join("p"), &big(), LATE);
    assert_eq!(c.history().sessions["s1"].start, Start::Known(33));
    // A resumed session writes the same replies into a second file, then goes on.
    let copy = tmp.write(
        "p/a/s1/subagents/x.jsonl",
        &text(&[at("m1", root, (9, 9, 9))]),
    );
    append(&orig, &text(&[at("m3", root, (100, 0, 0))]));
    cycle(&mut c, &root.join("p"), &big(), LATE);
    assert!(copy.exists());
    assert_eq!(c.history().sessions["s1"].start, Start::Known(33));
}

#[test]
fn a_collector_told_not_to_look_for_repositories_looks_nowhere_and_keeps_the_name_held() {
    let tmp = TempDir::new("ing-repo-off");
    let root = tmp.path();
    let repo = root.join("fleet");
    fs::create_dir_all(repo.join(".git")).unwrap();
    let file = tmp.write("p/a/s1.jsonl", &text(&[at("m1", root, (1, 2, 30))]));
    let mut c = collector();
    c.find_repos(false);
    cycle(&mut c, &root.join("p"), &big(), LATE);
    assert_eq!(repo_of(&c, "s1"), "");
    assert!(c.looked_in.is_empty());

    // A name found before stays, and a directory with a repository is still not looked in.
    c.history.set_repo("s1", "held");
    append(&file, &text(&[at("m2", &repo, (1, 2, 30))]));
    cycle(&mut c, &root.join("p"), &big(), LATE);
    assert_eq!(repo_of(&c, "s1"), "held");
    assert!(c.looked_in.is_empty());

    // Turned on again, the next new directory is looked in.
    c.find_repos(true);
    append(&file, &text(&[at("m3", &repo, (1, 2, 30))]));
    cycle(&mut c, &root.join("p"), &big(), LATE);
    assert_eq!(repo_of(&c, "s1"), "fleet");
}
