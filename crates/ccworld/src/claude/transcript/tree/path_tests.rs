//! Tests that a look hands on the folder and name of each file as the path buffer it walks
//! with holds them, however deep it went and whatever the folders are called.

use super::*;
use crate::testutil::TempDir;
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs::File;
use std::os::unix::ffi::OsStrExt;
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

/// The folder and name of each file a look hands on, as the exact bytes of the folder.
fn handed(tree: &mut Tree, full: bool) -> Vec<(Vec<u8>, String)> {
    let mut out = Vec::new();
    tree.look_with(now(), full, &all, &mut |seen| {
        out.push((
            seen.dir.as_os_str().as_bytes().to_vec(),
            seen.name.to_owned(),
        ));
    });
    out
}

fn quiet(dir: &TempDir, rel: &str) {
    let path = dir.write(rel, "x");
    File::open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_millis(now() - 3_600_000))
        .unwrap();
}

#[test]
fn a_path_cut_back_is_the_path_it_was_even_with_a_slash_at_its_end() {
    for first in ["/a/b/", "/a/b", "/", "a//", ""] {
        let mut path = PathBuf::from(first);
        let len = path.as_os_str().len();
        path.push("name with space");
        path.push("deeper");
        cut(&mut path, len);
        assert_eq!(path.as_os_str(), OsStr::new(first));
    }
}

#[test]
fn every_look_names_the_folder_and_name_of_each_file_whatever_the_root_ends_in() {
    let dir = TempDir::new("tree-handed");
    let names = ["a b.jsonl", "c.jsonl"];
    for session in ["s 01", "s02"] {
        for name in names {
            quiet(&dir, &format!("{session}/agents/{name}"));
        }
    }
    dir.write("s 01/agents/skip.txt", "x");
    let slashed = PathBuf::from(format!("{}/", dir.path().display()));
    for root in [dir.path().to_path_buf(), slashed] {
        let folders: Vec<Vec<u8>> = ["s 01", "s02"]
            .iter()
            .map(|s| root.join(s).join("agents").as_os_str().as_bytes().to_vec())
            .collect();
        let mut tree = Tree::new(root.clone(), RULES);
        let mut seen = BTreeSet::new();
        // The first look reads every folder; the rest go through the folders that stand for
        // their session and through the share of a round; the last goes over every file.
        for look in 0..=2 * ROUNDS {
            for (folder, name) in handed(&mut tree, look == 2 * ROUNDS) {
                assert!(
                    folders.contains(&folder),
                    "{}",
                    String::from_utf8_lossy(&folder)
                );
                assert!(names.contains(&name.as_str()), "{name}");
                seen.insert((folder, name));
            }
        }
        assert_eq!(seen.len(), 4, "{root:?}");
        assert_eq!(tree.count(), 4);
    }
}

#[test]
fn a_look_hands_on_the_same_files_as_the_one_that_collects_them() {
    let dir = TempDir::new("tree-collected");
    for session in ["s1", "s2"] {
        quiet(&dir, &format!("{session}/agents/a.jsonl"));
    }
    let (mut by_ref, mut owned) = (
        Tree::new(dir.path().to_path_buf(), RULES),
        Tree::new(dir.path().to_path_buf(), RULES),
    );
    let mut got = Vec::new();
    owned.look(now(), false, &all, &mut got);
    let mut got: Vec<(PathBuf, u64, u64, u64)> = got
        .into_iter()
        .map(|s| (s.path, s.at_ms, s.len, s.born_ms))
        .collect();
    let mut lent = Vec::new();
    by_ref.look_with(now(), false, &all, &mut |s| {
        lent.push((s.dir.join(s.name), s.at_ms, s.len, s.born_ms));
    });
    got.sort();
    lent.sort();
    assert_eq!(lent.len(), 2);
    assert_eq!(got, lent);
}

#[test]
fn a_name_that_is_not_utf8_is_passed_over_and_the_files_beside_it_are_not() {
    let dir = TempDir::new("tree-odd-name");
    quiet(&dir, "s1/agents/a b.jsonl");
    quiet(&dir, "s1/agents/c.jsonl");
    // A file system that refuses such a name has nothing to pass over.
    let odd = dir
        .path()
        .join("s1/agents")
        .join(OsStr::from_bytes(b"x\xFF.jsonl"));
    let made = File::create(odd).is_ok();
    let mut tree = Tree::new(dir.path().to_path_buf(), RULES);
    let first = handed(&mut tree, false);
    assert_eq!(first.len(), 2, "odd name made: {made}");
    assert_eq!(tree.count(), 2);
    let mut later = BTreeSet::new();
    for _ in 0..ROUNDS {
        later.extend(handed(&mut tree, false).into_iter().map(|(_, name)| name));
    }
    assert_eq!(later.len(), 2);
}
