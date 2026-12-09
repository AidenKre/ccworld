//! Tests that a transcript's read problems reach the debug log by file hash, line place and
//! kind, and that its text never does.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::debug::Level;
use crate::debug::capture::{HOME, capture};
use crate::debug::redact::file_id;
use crate::testutil::TempDir;

#[test]
fn a_line_that_is_no_object_or_names_no_type_is_a_problem_and_a_blank_one_is_not() {
    assert_eq!(line_problem(""), None);
    assert_eq!(line_problem("   "), None);
    assert_eq!(line_problem(r#"{"type":"user"}"#), None);
    assert_eq!(line_problem(r#"  {"type":"assistant","x":1}  "#), None);
    assert_eq!(line_problem("plain words"), Some("not_an_object"));
    assert_eq!(line_problem(r#"["type"]"#), Some("not_an_object"));
    assert_eq!(line_problem(r#"{"message":{}}"#), Some("no_type"));
    assert_eq!(line_problem(r#"{"type":5}"#), Some("no_type"));
}

#[test]
fn bad_lines_are_written_with_their_place_and_never_their_text() {
    let dir = TempDir::new("tr-badline");
    let path = dir.path().join("trkxk4m1.jsonl");
    let prompt = "please delete the production database";
    let text = format!(
        "{}\n{{\"type\":\"user\"}}\nnot json at all {prompt} {HOME}/x\n\n{{\"note\":\"{prompt}\"}}\n",
        r#"{"type":"system"}"#
    );
    fs::write(&path, text).unwrap();
    let mut reader = TranscriptReader::open(path.clone(), 1 << 20);
    let got = capture(Level::Warn, || {
        reader.poll(1_000);
    });
    let id = file_id(&path.to_string_lossy());
    let lines = got.find("transcript", "bad_line", &id);
    let tails: Vec<&str> = lines
        .iter()
        .map(|l| l.split(r#""fields":"#).nth(1).unwrap())
        .collect();
    assert_eq!(
        tails,
        [
            format!(r#"{{"file":"{id}","line":3,"kind":"not_an_object"}}}}"#),
            format!(r#"{{"file":"{id}","line":5,"kind":"no_type"}}}}"#),
        ]
    );
    let all = got.text();
    for private in ["production", "delete", HOME, "trkxk4m1"] {
        assert!(!all.contains(private), "{private}");
    }
    // A second poll reads nothing new and writes nothing more.
    let again = capture(Level::Warn, || {
        reader.poll(2_000);
    });
    assert_eq!(again.find("transcript", "bad_line", &id).len(), 0);
}

#[test]
fn line_places_go_on_counting_across_polls() {
    let dir = TempDir::new("tr-badplace");
    let path = dir.path().join("trkxk5m1.jsonl");
    fs::write(&path, "{\"type\":\"user\"}\n{\"type\":\"user\"}\n").unwrap();
    let mut reader = TranscriptReader::open(path.clone(), 1 << 20);
    let id = file_id(&path.to_string_lossy());
    let got = capture(Level::Warn, || {
        reader.poll(1_000);
        let mut f = fs::OpenOptions::new().append(true).open(&path).unwrap();
        std::io::Write::write_all(&mut f, b"junk\n").unwrap();
        reader.poll(2_000);
    });
    let lines = got.find("transcript", "bad_line", &id);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains(r#""line":3,"#), "{lines:?}");
}

#[test]
fn an_unreadable_transcript_is_written_once_with_the_kind_of_the_error() {
    let dir = TempDir::new("tr-unreadable");
    let path = dir.path().join("trkxk6m1.jsonl");
    fs::write(&path, "{\"type\":\"user\"}\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    let mut reader = TranscriptReader::open(path.clone(), 1 << 20);
    let id = file_id(&path.to_string_lossy());
    let got = capture(Level::Warn, || {
        assert!(!reader.poll(1_000));
        assert!(!reader.poll(2_000));
    });
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let lines = got.find("transcript", "read_failed", &id);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].ends_with(&format!(
            r#""fields":{{"file":"{id}","kind":"PermissionDenied"}}}}"#
        )),
        "{lines:?}"
    );
}
