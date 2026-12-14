//! Tests for which file a reply is credited to and which cursors survive: a fork read after
//! its original, and a folder that cannot be entered.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::thread::sleep;
use std::time::Duration;

use super::tests::{append, big, collector, cycle, line, sum, text};
use super::*;
use crate::testutil::TempDir;
use crate::tokens::{Ledger, fake};

/// A time far after every file below.
const LATE: u64 = super::tests::T0 + 10 * KEEP_MS;

#[test]
fn a_fork_born_after_its_original_does_not_take_the_replies_they_share() {
    let tmp = TempDir::new("ord-fork");
    let orig = tmp.write("p/a/orig.jsonl", &text(&[line("m1", 5), line("m2", 6)]));
    // Creation times are told apart to the millisecond.
    sleep(Duration::from_millis(20));
    let fork = tmp.write(
        "p/a/fork.jsonl",
        &text(&[line("m1", 5), line("m2", 6), line("m3", 7)]),
    );
    sleep(Duration::from_millis(20));
    // The original is used again after the fork was made: it was born first but written last,
    // so ordering by the last write would read the fork first and credit it the shared replies.
    append(&orig, &text(&[line("m4", 8)]));
    let files = scan(&tmp.path().join("p"));
    let of = |name: &str| files.iter().find(|f| f.session() == name).unwrap();
    assert!(of("orig").born_ms < of("fork").born_ms);
    assert!(of("orig").mtime_ms > of("fork").mtime_ms);
    assert_eq!(of("fork").path(), fork);
    let mut c = collector();
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    assert_eq!(sum(&c, "orig").counts.output, 5 + 6 + 8);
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

#[test]
fn only_the_cursors_of_unlisted_files_are_asked_about() {
    let tmp = TempDir::new("ord-stat");
    let a = tmp.write("p/a/s1.jsonl", &text(&[line("m1", 5)]));
    let b = tmp.write("p/a/s2.jsonl", &text(&[line("m2", 6)]));
    let c_file = tmp.write("p/a/s3.jsonl", &text(&[line("m3", 7)]));
    let mut c = collector();
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    let listed: Vec<FileMeta> = scan(&tmp.path().join("p"))
        .into_iter()
        .filter(|f| f.path() != c_file)
        .collect();
    assert_eq!(listed.len(), 2);

    let asked = std::cell::RefCell::new(Vec::new());
    let unreadable = |path: &Path| {
        asked.borrow_mut().push(path.to_path_buf());
        Err(io::Error::from(ErrorKind::PermissionDenied))
    };
    assert!(!c.forget_missing_with(&listed, &unreadable));
    assert_eq!(
        *asked.borrow(),
        std::slice::from_ref(&c_file),
        "only the unlisted one"
    );
    assert_eq!(c.ledger().cursors().len(), 3, "an unreadable file is kept");

    asked.borrow_mut().clear();
    let absent = |path: &Path| {
        asked.borrow_mut().push(path.to_path_buf());
        Err(io::Error::from(ErrorKind::NotFound))
    };
    assert!(c.forget_missing_with(&listed, &absent));
    assert_eq!(*asked.borrow(), std::slice::from_ref(&c_file));
    let kept: Vec<PathBuf> = c.ledger().cursors().into_keys().collect();
    assert_eq!(kept, [a, b]);
}

#[test]
fn a_compaction_copied_into_a_fork_is_credited_to_its_original_once() {
    let tmp = TempDir::new("ord-compact");
    let mark = r#"{"type":"system","subtype":"compact_boundary","timestamp":"2026-01-02T03:04:05.000Z","uuid":"c1","compactMetadata":{"trigger":"manual","preTokens":9}}"#;
    let orig = tmp.write("p/a/orig.jsonl", &text(&[line("m1", 5)]));
    let mut c = collector();
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    append(&orig, &text(&[mark.to_owned()]));
    let after = cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    assert!(after.totals_changed && after.dirty);
    sleep(Duration::from_millis(20));
    tmp.write("p/a/fork.jsonl", &text(&[line("m1", 5), mark.to_owned()]));
    let forked = cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    assert!(!forked.totals_changed);
    let compactions = |session: &str| -> u64 {
        c.history()
            .sessions
            .get(session)
            .map_or(0, |s| s.hour_detail.values().map(|d| d.compactions).sum())
    };
    assert_eq!((compactions("orig"), compactions("fork")), (1, 0));
}

#[test]
fn what_lookups_copied_is_kept_only_while_there_is_more_to_read() {
    let tmp = TempDir::new("ord-rest");
    tmp.write("p/a/s1.jsonl", &text(&[line("m1", 5)]));
    tmp.write("p/a/s2.jsonl", &text(&[line("m2", 6)]));
    // More ids, each from a file of its own, than are looked for one file at a time.
    let mut ledger = Ledger::default();
    for n in 0..1100 {
        ledger.admit_key(&tmp.path().join(format!("old{n}")), &format!("k{n}"));
    }
    for n in 0..1100 {
        ledger.admit_key(Path::new("/nowhere"), &format!("k{n}"));
    }
    assert!(ledger.union.copied());
    let mut c = Collector::new(History::default(), ledger);
    let little = Budget { bytes: 1, ..big() };
    let part = cycle(&mut c, &tmp.path().join("p"), &little, LATE);
    assert_eq!(part.reach, Reach::Partial);
    assert!(c.ledger.union.copied());
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    assert!(!c.ledger.union.copied());
}

#[test]
fn what_lookups_copied_of_filed_ids_is_dropped_after_any_pass() {
    let tmp = TempDir::new("ord-pause");
    tmp.write("p/a/s1.jsonl", &text(&[line("m1", 5)]));
    tmp.write("p/a/s2.jsonl", &text(&[line("m2", 6)]));
    let mut ledger = Ledger::default();
    ledger.file_ids(fake::scratch());
    for n in 0..10 {
        ledger.admit_key(&tmp.path().join(format!("old{n}")), &format!("k{n}"));
    }
    ledger.rest();
    for n in 0..10 {
        ledger.admit_key(Path::new("/nowhere"), &format!("k{n}"));
    }
    assert!(ledger.union.copied());
    let mut c = Collector::new(History::default(), ledger);
    let little = Budget { bytes: 1, ..big() };
    let part = cycle(&mut c, &tmp.path().join("p"), &little, LATE);
    assert_eq!(part.reach, Reach::Partial);
    assert!(!c.ledger.union.copied());
}

#[test]
fn files_made_and_written_in_the_same_millisecond_are_read_by_path() {
    let tmp = TempDir::new("ord-tie");
    tmp.write("p/z/b-second.jsonl", &text(&[line("m1", 5)]));
    tmp.write("p/a/a-first.jsonl", &text(&[line("m1", 5)]));
    let mut files = scan(&tmp.path().join("p"));
    for file in &mut files {
        (file.born_ms, file.mtime_ms) = (1, 1);
    }
    files.sort_by_key(|f| std::cmp::Reverse(f.path()));
    let mut c = collector();
    c.cycle(&files, &big(), LATE, &|| LATE);
    assert_eq!(sum(&c, "a-first").counts.output, 5);
}
