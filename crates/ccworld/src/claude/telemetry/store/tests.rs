//! Tests for the telemetry file: its modes, appending, and what it has already written.

use super::{FILE, Store};
use crate::claude::telemetry::otlp::Record;
use crate::testutil::TempDir;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::PathBuf;

fn open(dir: &TempDir) -> (Store, PathBuf) {
    let uid = fs::metadata(dir.path()).unwrap().uid();
    let telemetry = dir.path().join("state/telemetry");
    (Store::open(&telemetry, uid).unwrap(), telemetry.join(FILE))
}

fn rec(id: Option<&str>, line: &str) -> Record {
    Record {
        request_id: id.map(str::to_string),
        line: line.to_string(),
    }
}

fn mode(path: &std::path::Path) -> u32 {
    fs::metadata(path).unwrap().mode() & 0o777
}

#[test]
fn the_directory_is_made_0700_and_the_file_0600() {
    let dir = TempDir::new("telemetry-store");
    let (_store, file) = open(&dir);
    assert_eq!(mode(file.parent().unwrap()), 0o700);
    assert_eq!(mode(&file), 0o600);
    assert_eq!(fs::read_to_string(&file).unwrap(), "");
}

#[test]
fn an_older_file_that_others_could_read_is_made_0600() {
    let dir = TempDir::new("telemetry-store");
    let file = dir.write("state/telemetry/api_requests.jsonl", "{\"old\":1}\n");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    let (mut store, again) = open(&dir);
    assert_eq!(again, file);
    assert_eq!(mode(&file), 0o600);
    store.append(vec![rec(None, "{\"new\":2}")]).unwrap();
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "{\"old\":1}\n{\"new\":2}\n"
    );
}

#[test]
fn a_file_path_that_is_a_link_or_a_directory_is_refused() {
    let dir = TempDir::new("telemetry-store");
    let uid = fs::metadata(dir.path()).unwrap().uid();
    let telemetry = dir.path().join("state/telemetry");
    fs::create_dir_all(&telemetry).unwrap();
    fs::set_permissions(&telemetry, fs::Permissions::from_mode(0o700)).unwrap();
    let elsewhere = dir.write("elsewhere", "kept");
    symlink(&elsewhere, telemetry.join(FILE)).unwrap();
    let error = Store::open(&telemetry, uid).err().unwrap();
    assert!(error.to_string().contains("not a regular file"), "{error}");
    assert_eq!(fs::read_to_string(&elsewhere).unwrap(), "kept");
    fs::remove_file(telemetry.join(FILE)).unwrap();
    fs::create_dir(telemetry.join(FILE)).unwrap();
    assert!(Store::open(&telemetry, uid).is_err());
}

#[test]
fn a_directory_others_can_write_is_refused() {
    let dir = TempDir::new("telemetry-store");
    let uid = fs::metadata(dir.path()).unwrap().uid();
    let telemetry = dir.path().join("open");
    fs::create_dir(&telemetry).unwrap();
    fs::set_permissions(&telemetry, fs::Permissions::from_mode(0o777)).unwrap();
    assert!(Store::open(&telemetry, uid).is_err());
}

#[test]
fn each_batch_is_appended_one_line_per_record() {
    let dir = TempDir::new("telemetry-store");
    let (mut store, file) = open(&dir);
    assert_eq!(
        store
            .append(vec![rec(Some("a"), "{\"n\":1}"), rec(None, "{\"n\":2}")])
            .unwrap(),
        2
    );
    assert_eq!(store.append(vec![]).unwrap(), 0);
    assert_eq!(store.append(vec![rec(Some("b"), "{\"n\":3}")]).unwrap(), 1);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "{\"n\":1}\n{\"n\":2}\n{\"n\":3}\n"
    );
}

#[test]
fn a_request_id_already_written_is_not_written_again() {
    let dir = TempDir::new("telemetry-store");
    let (mut store, file) = open(&dir);
    store.append(vec![rec(Some("a"), "{\"n\":1}")]).unwrap();
    assert_eq!(store.append(vec![rec(Some("a"), "{\"n\":2}")]).unwrap(), 0);
    assert_eq!(store.append(vec![rec(Some("b"), "{\"n\":3}")]).unwrap(), 1);
    assert_eq!(fs::read_to_string(&file).unwrap(), "{\"n\":1}\n{\"n\":3}\n");
}

#[test]
fn a_repeat_inside_one_batch_is_written_once_and_records_without_an_id_always() {
    let dir = TempDir::new("telemetry-store");
    let (mut store, file) = open(&dir);
    let batch = vec![
        rec(Some("a"), "{\"n\":1}"),
        rec(Some("a"), "{\"n\":2}"),
        rec(None, "{\"n\":3}"),
        rec(None, "{\"n\":3}"),
    ];
    assert_eq!(store.append(batch).unwrap(), 3);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "{\"n\":1}\n{\"n\":3}\n{\"n\":3}\n"
    );
}

#[test]
fn the_oldest_ids_are_forgotten_first() {
    let dir = TempDir::new("telemetry-store");
    let (store, file) = open(&dir);
    let mut store = store.with_capacity(2);
    for id in ["a", "b", "c"] {
        store.append(vec![rec(Some(id), id)]).unwrap();
    }
    // `a` fell out of the two remembered; `b` and `c` did not.
    let written = store
        .append(vec![
            rec(Some("c"), "c2"),
            rec(Some("b"), "b2"),
            rec(Some("a"), "a2"),
        ])
        .unwrap();
    assert_eq!(written, 1);
    assert_eq!(fs::read_to_string(&file).unwrap(), "a\nb\nc\na2\n");
    assert_eq!(store.seen.len(), 2);
    assert_eq!(store.order.len(), 2);
}

#[test]
fn a_failed_write_remembers_nothing() {
    let dir = TempDir::new("telemetry-store");
    let (store, file) = open(&dir);
    let mut store = store.unwritable(&file);
    assert!(store.append(vec![rec(Some("a"), "{\"n\":1}")]).is_err());
    assert!(store.seen.is_empty());
    assert!(store.order.is_empty());
}

#[test]
fn a_write_that_fails_half_way_leaves_no_half_line_for_the_next_batch() {
    let dir = TempDir::new("telemetry-store");
    let (mut store, file) = open(&dir);
    store.append(vec![rec(None, "{\"first\":1}")]).unwrap();
    let failed = store.put(b"{\"half\":", |file, bytes| {
        file.write_all(&bytes[..4])?;
        Err(io::Error::other("disk full"))
    });
    assert_eq!(failed.unwrap_err().to_string(), "disk full");
    assert_eq!(fs::read_to_string(&file).unwrap(), "{\"first\":1}\n");
    store.append(vec![rec(None, "{\"next\":2}")]).unwrap();
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "{\"first\":1}\n{\"next\":2}\n"
    );
}

#[test]
fn a_write_that_succeeds_is_kept_whole() {
    let dir = TempDir::new("telemetry-store");
    let (mut store, file) = open(&dir);
    store.put(b"abc\n", Write::write_all).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "abc\n");
}
