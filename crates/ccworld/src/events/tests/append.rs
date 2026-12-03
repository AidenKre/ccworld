//! Tests for `append` and the rotation, each inside its own `TempDir`.

use super::*;
use crate::testutil::TempDir;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

fn own_uid(dir: &TempDir) -> u32 {
    fs::metadata(dir.path()).unwrap().uid()
}

fn lines_of(path: &Path) -> Vec<String> {
    sys::read_capped(path, 1 << 20)
        .unwrap()
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn append_twice_gives_two_lines_in_a_private_file_and_dir() {
    let tmp = TempDir::new("append");
    let dir = tmp.path().join("events");
    append(&dir, own_uid(&tmp), &minimal()).unwrap();
    append(&dir, own_uid(&tmp), &full_with_session("s1")).unwrap();
    let file = dir.join("s1.jsonl");
    assert_eq!(
        lines_of(&file),
        vec![
            encode(&minimal()).trim_end().to_string(),
            encode(&full_with_session("s1")).trim_end().to_string()
        ]
    );
    assert_eq!(fs::metadata(&file).unwrap().mode() & 0o777, 0o600);
    assert_eq!(fs::metadata(&dir).unwrap().mode() & 0o777, 0o700);
}

fn full_with_session(id: &str) -> EventLine {
    EventLine {
        session_id: id.to_string(),
        ..full()
    }
}

#[test]
fn append_accepts_a_128_char_session_id() {
    let tmp = TempDir::new("id128");
    let id = "x".repeat(128);
    append(tmp.path(), own_uid(&tmp), &full_with_session(&id)).unwrap();
    assert_eq!(lines_of(&tmp.path().join(format!("{id}.jsonl"))).len(), 1);
}

#[test]
fn append_refuses_a_bad_session_id_and_creates_nothing() {
    let tmp = TempDir::new("badid");
    let dir = tmp.path().join("events");
    for id in ["../x".to_string(), String::new(), "x".repeat(129)] {
        let err = append(&dir, own_uid(&tmp), &full_with_session(&id)).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput, "{id}");
    }
    assert!(!dir.exists());
    assert!(!tmp.path().join("x.jsonl").exists());
}

#[test]
fn append_refuses_a_dir_others_can_write_and_writes_nothing() {
    let tmp = TempDir::new("open");
    let dir = tmp.path().join("events");
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o777)).unwrap();
    let err = append(&dir, own_uid(&tmp), &minimal()).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::PermissionDenied);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
}

#[test]
fn append_refuses_a_symlinked_dir_and_writes_nothing() {
    let tmp = TempDir::new("link");
    let real = tmp.path().join("real");
    fs::create_dir(&real).unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o700)).unwrap();
    let dir = tmp.path().join("events");
    symlink(&real, &dir).unwrap();
    let err = append(&dir, own_uid(&tmp), &minimal()).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::PermissionDenied);
    assert_eq!(fs::read_dir(&real).unwrap().count(), 0);
}

#[test]
fn append_refuses_a_dir_of_another_user() {
    let tmp = TempDir::new("uid");
    let other = own_uid(&tmp).wrapping_add(1);
    let err = append(tmp.path(), other, &minimal()).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::PermissionDenied);
    assert!(!tmp.path().join("s1.jsonl").exists());
}

/// Creates `name` in `tmp` as a sparse file of `len` bytes and returns its path.
fn sized(tmp: &TempDir, name: &str, len: u64) -> PathBuf {
    let path = tmp.path().join(name);
    fs::File::create(&path).unwrap().set_len(len).unwrap();
    path
}

#[test]
fn a_file_of_exactly_rotate_at_is_not_rotated() {
    let tmp = TempDir::new("rot0");
    let file = sized(&tmp, "s1.jsonl", ROTATE_AT);
    append(tmp.path(), own_uid(&tmp), &minimal()).unwrap();
    let line = encode(&minimal());
    assert_eq!(
        fs::metadata(&file).unwrap().len(),
        ROTATE_AT + line.len() as u64
    );
    assert!(!tmp.path().join(rotated_name("s1")).exists());
}

#[test]
fn a_file_one_byte_over_rotate_at_is_rotated_before_the_append() {
    let tmp = TempDir::new("rot1");
    let file = sized(&tmp, "s1.jsonl", ROTATE_AT + 1);
    append(tmp.path(), own_uid(&tmp), &minimal()).unwrap();
    assert_eq!(
        lines_of(&file),
        vec![encode(&minimal()).trim_end().to_string()]
    );
    let rotated = tmp.path().join(rotated_name("s1"));
    assert_eq!(fs::metadata(&rotated).unwrap().len(), ROTATE_AT + 1);
}

#[test]
fn rotation_replaces_an_older_rotated_file() {
    let tmp = TempDir::new("rot2");
    let rotated = tmp.write("s1.jsonl.1", "old\n");
    let file = sized(&tmp, "s1.jsonl", ROTATE_AT + 1);
    append(tmp.path(), own_uid(&tmp), &minimal()).unwrap();
    assert_eq!(fs::metadata(&rotated).unwrap().len(), ROTATE_AT + 1);
    assert_eq!(lines_of(&file).len(), 1);
}

#[test]
fn rotation_leaves_other_sessions_alone() {
    let tmp = TempDir::new("rot3");
    let other = sized(&tmp, "s2.jsonl", ROTATE_AT + 1);
    append(tmp.path(), own_uid(&tmp), &minimal()).unwrap();
    assert_eq!(fs::metadata(&other).unwrap().len(), ROTATE_AT + 1);
    assert!(!tmp.path().join(rotated_name("s2")).exists());
}

#[test]
fn the_limits_are_4_kib_a_line_and_8_mib_a_file() {
    assert_eq!(MAX_LINE, 4096);
    assert_eq!(ROTATE_AT, 8_388_608);
}

#[test]
fn a_rotation_that_fails_stops_the_append() {
    let tmp = TempDir::new("rotfail");
    // A directory with something in it cannot be replaced by a rename.
    tmp.write("s1.jsonl.1/keep", "x");
    let file = sized(&tmp, "s1.jsonl", ROTATE_AT + 1);
    assert!(append(tmp.path(), own_uid(&tmp), &minimal()).is_err());
    assert_eq!(fs::metadata(&file).unwrap().len(), ROTATE_AT + 1);
}

#[test]
fn a_hook_late_to_rotate_leaves_the_fresh_file_in_place() {
    let tmp = TempDir::new("race");
    let path = sized(&tmp, "s1.jsonl", ROTATE_AT + 1);
    let rotated = tmp.path().join(rotated_name("s1"));
    // Hook B opens the full file, then hook A rotates it and appends to a fresh one.
    let stale = open_append(&path).unwrap();
    fs::rename(&path, &rotated).unwrap();
    fs::write(&path, encode(&minimal())).unwrap();
    let mut file = rotate_if_full(stale, &path, &rotated).unwrap();
    write_line(&mut file, &encode(&full_with_session("s1"))).unwrap();
    assert_eq!(
        lines_of(&path),
        vec![
            encode(&minimal()).trim_end().to_string(),
            encode(&full_with_session("s1")).trim_end().to_string()
        ]
    );
    assert_eq!(fs::metadata(&rotated).unwrap().len(), ROTATE_AT + 1);
}

#[test]
fn rotation_waits_for_a_hook_holding_the_lock() {
    let tmp = TempDir::new("lock");
    let path = sized(&tmp, "s1.jsonl", ROTATE_AT + 1);
    let rotated = tmp.path().join(rotated_name("s1"));
    let holder = File::open(&path).unwrap();
    holder.lock().unwrap();
    let (done, finished) = mpsc::channel();
    let worker = {
        let (path, rotated) = (path.clone(), rotated.clone());
        let file = open_append(&path).unwrap();
        thread::spawn(move || {
            let result = rotate_if_full(file, &path, &rotated).map(|_| ());
            done.send(()).unwrap();
            result
        })
    };
    assert!(finished.recv_timeout(Duration::from_millis(30)).is_err());
    assert!(!rotated.exists());
    holder.unlock().unwrap();
    worker.join().unwrap().unwrap();
    assert_eq!(fs::metadata(&rotated).unwrap().len(), ROTATE_AT + 1);
    assert_eq!(fs::metadata(&path).unwrap().len(), 0);
}

/// Takes at most three bytes per call, as a full disk might.
struct Short(Vec<u8>);

impl Write for Short {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = buf.len().min(3);
        self.0.extend_from_slice(&buf[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_short_write_is_an_error() {
    let mut out = Short(Vec::new());
    let err = write_line(&mut out, "abcdef\n").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::WriteZero);
    assert_eq!(out.0, b"abc");
}

#[test]
fn a_whole_write_is_ok_and_writes_the_line() {
    let mut out = Vec::new();
    write_line(&mut out, "abc\n").unwrap();
    assert_eq!(out, b"abc\n");
}
