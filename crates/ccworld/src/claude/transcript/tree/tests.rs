//! Tests for the remembered folder tree, each inside its own `TempDir`.

use super::*;
use crate::testutil::TempDir;
use folder::in_name_order;
use std::collections::BTreeSet;
use std::fs::File;
use std::time::Duration;

/// The look's own clock: far enough after the folders were made for them to count as settled.
fn now() -> u64 {
    ms(SystemTime::now()).unwrap() + 100_000
}

const RULES: Rules = Rules {
    file: |_, name| {
        std::path::Path::new(name)
            .extension()
            .is_some_and(|e| e == "jsonl")
    },
    dir: |level, _| level < 1,
    link: |_, _| false,
    sole: |_| None,
};

fn set_time(path: &std::path::Path, ms_after_epoch: u64) {
    File::open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_millis(ms_after_epoch))
        .unwrap();
}

/// A folder of `n` files written an hour before `now()`.
fn cold(dir: &TempDir, sub: &str, n: usize) {
    for i in 0..n {
        let path = dir.write(&format!("{sub}f{i:03}.jsonl"), "x");
        set_time(&path, now() - 3_600_000);
    }
}

fn all(_: u64) -> bool {
    true
}

fn names(seen: &[Seen]) -> Vec<String> {
    let mut v: Vec<String> = seen
        .iter()
        .map(|s| s.path.file_name().unwrap().to_str().unwrap().to_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn the_first_look_reads_everything_and_a_quiet_folder_is_then_swept_in_shares() {
    let dir = TempDir::new("tree-sweep");
    cold(&dir, "", 60);
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    let mut out = Vec::new();
    assert!(!tree.look(now(), false, &all, &mut out));
    assert_eq!(out.len(), 60);
    assert_eq!(tree.count(), 60);
    let before = tree.stats();
    let mut swept = Vec::new();
    for _ in 0..ROUNDS {
        let mut out = Vec::new();
        tree.look(now(), false, &all, &mut out);
        assert!(out.len() < 60, "a share of the files each look");
        swept.extend(out);
    }
    assert_eq!(names(&swept).len(), 60);
    let mut once = names(&swept);
    once.dedup();
    assert_eq!(once.len(), 60, "each file once in a round of looks");
    assert_eq!(tree.stats() - before, (ROUNDS + 60) as u64);
}

#[test]
fn a_cold_file_in_a_folder_that_changes_at_every_look_is_still_seen_within_a_round() {
    let dir = TempDir::new("tree-churn");
    cold(&dir, "", 30);
    let target = dir.path().join("f007.jsonl");
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    tree.look(now(), false, &all, &mut Vec::new());
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&target)
        .unwrap();
    std::io::Write::write_all(&mut file, b"more").unwrap();
    let mut grown = false;
    for i in 0..ROUNDS {
        dir.write(&format!("new{i}.jsonl"), "x");
        let mut out = Vec::new();
        tree.look(now(), false, &all, &mut out);
        grown |= out.iter().any(|s| s.path == target && s.len == 5);
    }
    assert!(grown);
}

#[test]
fn a_folder_with_no_files_of_its_own_is_never_reported_to_lose_one_nor_stat_ed_for_it() {
    let empty = TempDir::new("tree-empty");
    let only_below = TempDir::new("tree-no-files");
    cold(&only_below, "sub/", 3);
    let mut seen = 0;
    for (dir, files) in [(&empty, 0), (&only_below, 3)] {
        let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
        tree.look(now(), false, &all, &mut Vec::new());
        let before = tree.stats();
        let gone = (0..2 * ROUNDS)
            .filter(|_| tree.look(now(), false, &all, &mut Vec::new()))
            .count();
        assert_eq!(gone, 0);
        assert_eq!(tree.count(), files);
        // A call on each folder at every look, and on each file once in a round.
        let folders = if files == 0 { 1 } else { 2 };
        seen += tree.stats() - before - u64::try_from(2 * ROUNDS * folders).unwrap();
    }
    assert_eq!(seen, 2 * 3);
}

#[test]
fn a_cold_file_that_grows_is_seen_within_a_round_of_looks_and_a_recent_one_at_once() {
    let dir = TempDir::new("tree-growth");
    cold(&dir, "", 12);
    let recent = dir.write("recent.jsonl", "a");
    set_time(&recent, now() - 10_000);
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    tree.look(now(), false, &all, &mut Vec::new());
    std::fs::write(dir.path().join("f005.jsonl"), "grown").unwrap();
    std::fs::write(&recent, "grown too").unwrap();
    set_time(&dir.path().join("f005.jsonl"), now() - 1_000);
    set_time(&recent, now() - 1_000);
    let mut grown_cold = 0;
    for _ in 0..ROUNDS {
        let mut out = Vec::new();
        tree.look(now(), false, &all, &mut out);
        let of = |n: &str| {
            out.iter()
                .filter(|s| s.path.ends_with(n))
                .map(|s| s.len)
                .max()
        };
        assert_eq!(of("recent.jsonl"), Some(9), "every look");
        grown_cold += usize::from(of("f005.jsonl") == Some(5));
    }
    // Found in its share, and, being written lately now, looked at in every look after it.
    assert!((1..=ROUNDS).contains(&grown_cold));
}

#[test]
fn a_new_file_is_found_at_the_next_look_and_a_removed_one_is_reported() {
    let dir = TempDir::new("tree-changes");
    cold(&dir, "", 5);
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    tree.look(now(), false, &all, &mut Vec::new());
    let made = dir.write("new.jsonl", "n");
    set_time(&made, now() - 3_600_000);
    set_time(dir.path(), now() - 3_000);
    let mut out = Vec::new();
    assert!(!tree.look(now(), false, &all, &mut out));
    assert!(names(&out).contains(&"new.jsonl".to_owned()));
    assert_eq!(tree.count(), 6);
    std::fs::remove_file(dir.path().join("f001.jsonl")).unwrap();
    set_time(dir.path(), now() - 2_000_000);
    assert!(tree.look(now(), false, &all, &mut Vec::new()));
    assert_eq!(tree.count(), 5);
    assert!(!tree.look(now(), false, &all, &mut Vec::new()));
}

#[test]
fn a_cold_file_removed_without_the_folder_noticed_is_reported_when_its_share_comes() {
    let dir = TempDir::new("tree-vanish");
    cold(&dir, "", 6);
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    tree.look(now(), false, &all, &mut Vec::new());
    let mtime = std::fs::metadata(dir.path()).unwrap().modified().unwrap();
    std::fs::remove_file(dir.path().join("f003.jsonl")).unwrap();
    File::open(dir.path()).unwrap().set_modified(mtime).unwrap();
    let removed = (0..ROUNDS)
        .filter(|_| tree.look(now(), false, &all, &mut Vec::new()))
        .count();
    assert_eq!(removed, 1);
    assert_eq!(tree.count(), 5);
}

#[test]
fn a_folder_changed_a_moment_ago_is_read_again_at_every_look() {
    let dir = TempDir::new("tree-settle");
    dir.write("a.jsonl", "x");
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    let soon = || ms(SystemTime::now()).unwrap();
    let mut out = Vec::new();
    tree.look(soon(), false, &all, &mut out);
    dir.write("b.jsonl", "x");
    let mut out = Vec::new();
    tree.look(soon(), false, &all, &mut out);
    assert!(names(&out).contains(&"b.jsonl".to_owned()));
}

#[test]
fn a_full_look_goes_over_every_file_and_every_folder_below() {
    let dir = TempDir::new("tree-full");
    cold(&dir, "", 3);
    cold(&dir, "sub/", 4);
    cold(&dir, "sub/deeper/", 2);
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    tree.look(now(), false, &all, &mut Vec::new());
    assert_eq!(tree.count(), 7, "level 1 is as deep as the rules go");
    let mut out = Vec::new();
    tree.look(now(), true, &all, &mut out);
    assert_eq!(out.len(), 7);
}

#[test]
fn only_the_files_want_accepts_are_passed_on_but_all_are_counted() {
    let dir = TempDir::new("tree-want");
    cold(&dir, "", 4);
    dir.write("other.txt", "x");
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    let mut out = Vec::new();
    tree.look(now(), true, &|at| at > now(), &mut out);
    assert_eq!(out, []);
    assert_eq!(tree.count(), 4);
}

#[test]
fn a_root_that_is_not_there_has_no_files_and_one_that_goes_is_reported() {
    let dir = TempDir::new("tree-root");
    let mut tree = Tree::new(dir.path().join("absent"), RULES);
    assert!(!tree.look(now(), false, &all, &mut Vec::new()));
    assert_eq!(tree.count(), 0);
    cold(&dir, "gone/", 2);
    let mut tree = Tree::new(dir.path().join("gone"), RULES);
    tree.look(now(), false, &all, &mut Vec::new());
    std::fs::remove_dir_all(dir.path().join("gone")).unwrap();
    assert!(tree.look(now(), false, &all, &mut Vec::new()));
    assert_eq!(tree.count(), 0);
}

#[test]
fn a_file_carries_its_length_and_both_times() {
    let dir = TempDir::new("tree-seen");
    let path = dir.write("a.jsonl", "four");
    set_time(&path, 5_000_000);
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    let mut out = Vec::new();
    tree.look(now(), false, &all, &mut out);
    assert_eq!(
        (out[0].path.clone(), out[0].at_ms, out[0].len),
        (path, 5_000_000, 4)
    );
    assert!(out[0].born_ms > 0);
}

/// How many of `files` cold files named as `cold` names them have their turn at the look the
/// tree has just made.
fn share(tree: &Tree, files: usize) -> u64 {
    let turns = (0..files).filter(|i| turn(&format!("f{i:03}.jsonl")) == tree.round);
    u64::try_from(turns.count()).unwrap()
}

/// Makes the folder `dir` look changed to the tree, whatever the clock's granularity.
fn touched(dir: &std::path::Path, at: u64) {
    set_time(dir, now() - at);
}

#[test]
fn in_one_look_a_folder_is_removed_another_is_new_and_the_rest_are_not_read_again() {
    let dir = TempDir::new("tree-subs");
    for (sub, files) in [("a/", 2), ("c/", 3), ("d/", 4)] {
        cold(&dir, sub, files);
    }
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    tree.look(now(), false, &all, &mut Vec::new());
    assert_eq!(tree.count(), 9);
    std::fs::remove_dir_all(dir.path().join("a")).unwrap();
    cold(&dir, "b/", 5);
    touched(dir.path(), 2_000_000);
    let before = tree.stats();
    let mut out = Vec::new();
    assert!(tree.look(now(), false, &all, &mut out), "a folder went");
    assert_eq!(tree.count(), 12);
    // The root, read; two folders kept, each looked at and not read; the new one, read, and
    // each of its files, which no one knew; and the share of the kept folders' files.
    let kept = share(&tree, 3) + share(&tree, 4);
    assert_eq!(tree.stats() - before, 2 + 2 + 2 + 5 + kept);
    let of_b = out
        .iter()
        .filter(|s| s.path.starts_with(dir.path().join("b")));
    assert_eq!(of_b.count(), 5, "every file of the new folder");
    touched(dir.path(), 1_000_000);
    let mut every = Vec::new();
    assert!(!tree.look(now(), true, &all, &mut every));
    let found: Vec<_> = every
        .iter()
        .map(|s| {
            let folder = s.path.parent().unwrap().file_name().unwrap();
            folder.to_str().unwrap().to_owned()
        })
        .collect();
    let of = |sub: &str| found.iter().filter(|f| *f == sub).count();
    assert_eq!((of("a"), of("b"), of("c"), of("d")), (0, 5, 3, 4));
}

#[test]
fn folders_are_found_again_however_the_file_system_lists_them() {
    let dir = TempDir::new("tree-order");
    let folders = 40;
    for i in 0..folders {
        // Not in order, in case the file system lists them as they were made.
        cold(&dir, &format!("s{:02}/", (i * 17) % folders), 1);
    }
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    tree.look(now(), false, &all, &mut Vec::new());
    for (n, extra) in ["zz", "mm", "aa"].into_iter().enumerate() {
        cold(&dir, &format!("{extra}/"), 1);
        touched(dir.path(), 2_000_000 + 1_000 * u64::try_from(n).unwrap());
        let known = u64::try_from(folders + n).unwrap();
        let before = tree.stats();
        assert!(!tree.look(now(), false, &all, &mut Vec::new()));
        // A folder is read at one stat of itself and one of its only file: the kept ones are
        // not, so that only the new one costs those.
        assert_eq!(
            tree.stats() - before,
            2 + known + known * share(&tree, 1) + 2 + 1
        );
    }
    assert_eq!(tree.count(), folders + 3);
}

#[test]
fn a_file_written_lately_is_looked_at_every_time_after_its_folder_is_read_again() {
    let dir = TempDir::new("tree-warm");
    cold(&dir, "", 12);
    let lately = ["zeta", "alpha", "mid"].map(|n| {
        let path = dir.write(&format!("{n}.jsonl"), "a");
        set_time(&path, now() - 10_000);
        path
    });
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    tree.look(now(), false, &all, &mut Vec::new());
    dir.write("new.jsonl", "n");
    touched(dir.path(), 2_000_000);
    tree.look(now(), false, &all, &mut Vec::new());
    for path in &lately {
        std::fs::write(path, "grown").unwrap();
        set_time(path, now() - 1_000);
    }
    for _ in 0..ROUNDS {
        let mut out = Vec::new();
        tree.look(now(), false, &all, &mut out);
        for path in &lately {
            let len = out.iter().find(|s| s.path == *path).map(|s| s.len);
            assert_eq!(len, Some(5), "{}", path.display());
        }
    }
}

#[test]
fn the_files_of_a_folder_are_passed_on_in_the_order_of_their_names() {
    let dir = TempDir::new("tree-name-order");
    let files = 61;
    for i in 0..files {
        // Not in order, in case the file system lists them as they were made.
        let path = dir.write(&format!("f{:03}.jsonl", (i * 37) % files), "x");
        set_time(&path, now() - 3_600_000);
    }
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    tree.look(now(), false, &all, &mut Vec::new());
    let mut passed = 0;
    for _ in 0..ROUNDS {
        let mut out = Vec::new();
        tree.look(now(), false, &all, &mut out);
        let seen: Vec<_> = out.iter().map(|s| s.path.clone()).collect();
        assert!(seen.is_sorted(), "{seen:?}");
        passed += seen.len();
    }
    assert_eq!(passed, files, "each file once in a round of looks");
    let held: Vec<&str> = tree.root.names.split('/').collect();
    assert!(held.is_sorted() && held.len() == files);
}

#[test]
fn a_folder_that_lists_no_file_holds_no_name() {
    assert_eq!(&*in_name_order(""), "");
    assert_eq!(
        &*in_name_order("b.jsonl/a.jsonl/é.jsonl"),
        "a.jsonl/b.jsonl/é.jsonl"
    );
}

#[test]
fn a_look_for_the_warm_files_alone_leaves_the_quiet_ones_it_knows() {
    let dir = TempDir::new("tree-warm");
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let now = u64::try_from(now.as_millis()).unwrap() + 100_000;
    let old = UNIX_EPOCH + Duration::from_millis(now - WARM_MS - 1);
    for n in 0..20 {
        let path = dir.write(&format!("old{n:02}"), "x");
        File::open(path).unwrap().set_modified(old).unwrap();
    }
    let rules = Rules {
        file: |_, _| true,
        dir: |_, _| false,
        link: |_, _| false,
        sole: |_| None,
    };
    let mut tree = Tree::new(dir.path().to_path_buf(), rules);
    let mut looked = |at: u64, full: bool| {
        let before = tree.stats();
        let mut files = 0;
        tree.look_shared(at, full, Share::Warm, &|_| true, &mut |_| files += 1);
        (files, tree.stats() - before)
    };
    // All are new: the folder, its listing and each file.
    assert_eq!(looked(now, false), (20, 22));
    for k in 1..=2 * ROUNDS as u64 {
        assert_eq!(looked(now + k * 1_000, false), (0, 1), "the folder alone");
    }
    assert_eq!(looked(now, true), (20, 22));
}

#[test]
fn a_warm_look_takes_turns_at_a_folder_of_many_warm_files() {
    let dir = TempDir::new("tree-warm-many");
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let now = u64::try_from(now.as_millis()).unwrap() + 100_000;
    let many = 2 * WARM_PER_LOOK;
    let paths: Vec<PathBuf> = (0..many)
        .map(|n| dir.write(&format!("f{n:03}"), "x"))
        .collect();
    let written = |path: &Path| {
        let at = UNIX_EPOCH + Duration::from_millis(now);
        File::open(path).unwrap().set_modified(at).unwrap();
    };
    for path in &paths {
        written(path);
    }
    let rules = Rules {
        file: |_, _| true,
        dir: |_, _| false,
        link: |_, _| false,
        sole: |_| None,
    };
    let mut tree = Tree::new(dir.path().to_path_buf(), rules);
    let mut looked = |at: u64, full: bool| {
        let before = tree.stats();
        let mut files = Vec::new();
        tree.look_shared(at, full, Share::Warm, &|_| true, &mut |seen| {
            files.push(seen.name.to_owned());
        });
        (files, tree.stats() - before)
    };
    assert_eq!(looked(now, false).0.len(), many);
    let (one, first) = looked(now, false);
    let (other, second) = looked(now, false);
    let each = 1 + WARM_PER_LOOK as u64;
    assert_eq!(
        (first, second),
        (each, each),
        "the folder and half the files"
    );
    let all: BTreeSet<&String> = one.iter().chain(&other).collect();
    assert_eq!(all.len(), many, "every file in two looks");
    // A folder read again takes turns too, and keeps those it leaves warm.
    let new = dir.write("g", "x");
    written(&new);
    let (read, _) = looked(now + 60_000, false);
    assert!(read.iter().any(|n| n == "g") && read.len() <= WARM_PER_LOOK + 1);
    assert_eq!(looked(now + 60_000, true).0.len(), many + 1);
}
