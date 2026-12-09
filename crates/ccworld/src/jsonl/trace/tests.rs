//! Tests for the read-problem lines: written once for a file that stays unreadable, again
//! when the kind changes or after a good read, and never with a line's text.

use super::*;
use crate::debug::capture::capture;
use std::path::PathBuf;

fn failure(kind: ErrorKind) -> io::Result<()> {
    Err(io::Error::new(
        kind,
        "denied at /work/ada/secret and a prompt",
    ))
}

#[test]
fn a_failure_is_written_once_with_its_kind_and_a_hash_of_the_file() {
    let path = PathBuf::from("/work/ada/proj/trkxk1m1.jsonl");
    let mut failing = None;
    let denied = failure(ErrorKind::PermissionDenied);
    let got = capture(Level::Warn, || {
        read_result("transcript", &path, &mut failing, &denied);
        read_result("transcript", &path, &mut failing, &denied);
    });
    let id = file_id("/work/ada/proj/trkxk1m1.jsonl");
    let lines = got.find("transcript", "read_failed", &id);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let want = format!(
        r#""level":"warn","area":"transcript","event":"read_failed","fields":{{"file":"{id}","kind":"PermissionDenied"}}}}"#
    );
    assert!(lines[0].ends_with(&want), "{lines:?}");
    assert_eq!(failing, Some(ErrorKind::PermissionDenied));
    let text = got.text();
    for private in ["secret", "prompt", "proj", "trkxk1m1"] {
        assert!(!text.contains(private), "{private}");
    }
}

#[test]
fn a_new_kind_or_a_failure_after_a_good_read_is_written_again() {
    let path = PathBuf::from("/work/ada/proj/trkxk2m1.jsonl");
    let id = file_id("/work/ada/proj/trkxk2m1.jsonl");
    let mut failing = None;
    let got = capture(Level::Warn, || {
        let denied = failure(ErrorKind::PermissionDenied);
        let invalid = failure(ErrorKind::InvalidData);
        read_result("events", &path, &mut failing, &denied);
        read_result("events", &path, &mut failing, &invalid);
        read_result("events", &path, &mut failing, &Ok(()));
        assert_eq!(failing, None);
        read_result("events", &path, &mut failing, &invalid);
    });
    let lines = got.find("events", "read_failed", &id);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[1].contains(r#""kind":"InvalidData""#));
}

#[test]
fn a_bad_line_is_written_with_the_file_hash_the_place_and_the_kind_and_nothing_else() {
    let path = PathBuf::from("/work/ada/proj/trkxk3m1.jsonl");
    let id = file_id("/work/ada/proj/trkxk3m1.jsonl");
    let got = capture(Level::Warn, || bad_line("transcript", &path, 41, "no_type"));
    let lines = got.find("transcript", "bad_line", &id);
    let want = format!(r#""fields":{{"file":"{id}","line":41,"kind":"no_type"}}}}"#);
    assert!(lines[0].ends_with(&want), "{lines:?}");
    let quiet = capture(Level::Error, || bad_line("transcript", &path, 1, "x"));
    assert_eq!(quiet.find("transcript", "bad_line", &id).len(), 0);
}
