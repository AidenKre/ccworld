//! Tests for which file a reply is credited to and which cursors survive: a fork read after
//! its original, and a folder that cannot be entered.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::thread::sleep;
use std::time::Duration;

use super::tests::{big, collector, cycle, line, sum, text};
use super::*;
use crate::testutil::TempDir;

/// A time far after every file below.
const LATE: u64 = super::tests::T0 + 10 * KEEP_MS;

#[test]
fn a_fork_newer_than_its_original_does_not_take_the_replies_they_share() {
    let tmp = TempDir::new("ord-fork");
    tmp.write("p/a/orig.jsonl", &text(&[line("m1", 5), line("m2", 6)]));
    // Creation times are told apart to the millisecond.
    sleep(Duration::from_millis(20));
    tmp.write(
        "p/a/fork.jsonl",
        &text(&[line("m1", 5), line("m2", 6), line("m3", 7)]),
    );
    let files = scan(&tmp.path().join("p"));
    let born = |name: &str| files.iter().find(|f| f.session == name).unwrap().born_ms;
    assert!(born("orig") < born("fork"));
    let mut c = collector();
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    assert_eq!(sum(&c, "orig").counts.output, 11);
    assert_eq!(sum(&c, "fork").counts.output, 7);
}

#[test]
fn a_folder_that_cannot_be_entered_keeps_its_files_cursors() {
    let tmp = TempDir::new("ord-denied");
    let file = tmp.write("p/a/s1.jsonl", &text(&[line("m1", 5)]));
    let mut c = collector();
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    let folder = file.parent().unwrap();
    fs::set_permissions(folder, fs::Permissions::from_mode(0o000)).unwrap();
    let again = cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    fs::set_permissions(folder, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(!again.dirty, "nothing was forgotten");
    assert!(c.ledger().cursors().contains_key(&file));
    // The file, back in view, is not read again.
    let back = cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    assert!(!back.dirty && !back.totals_changed);
    assert_eq!(sum(&c, "s1").counts.output, 5);
}

#[test]
fn a_deleted_file_still_loses_its_cursor() {
    let tmp = TempDir::new("ord-deleted");
    let file = tmp.write("p/a/s1.jsonl", &text(&[line("m1", 5)]));
    tmp.write("p/a/s2.jsonl", &text(&[line("m2", 6)]));
    let mut c = collector();
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    fs::remove_file(&file).unwrap();
    let after = cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    assert_eq!(after.reach, Reach::Pruned);
    assert!(!c.ledger().cursors().contains_key(&file));
}
