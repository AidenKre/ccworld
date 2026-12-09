//! Tests that problems in the event files reach the debug log by file hash, line place and
//! kind, and that the events' text never does. The hook has no log of its own, so the reader is
//! where these are seen.

use std::collections::BTreeSet;
use std::fs;

use super::*;
use crate::debug::Level;
use crate::debug::capture::{HOME, capture};
use crate::debug::redact::file_id;

#[test]
fn each_kind_of_event_line_problem_has_its_name() {
    let own = EventLine {
        session_id: "a".to_string(),
        ..EventLine::default()
    };
    let long = "x".repeat(MAX_LINE);
    assert_eq!(event_problem("junk", None, "a"), Some("undecodable"));
    assert_eq!(event_problem(&long, None, "a"), Some("too_long"));
    assert_eq!(event_problem("   ", None, "a"), None);
    assert_eq!(event_problem("{}", Some(&own), "b"), Some("other_session"));
    assert_eq!(event_problem("{}", Some(&own), "a"), None);
}

#[test]
fn a_bad_event_line_is_written_with_its_place_and_never_its_text() {
    let dir = TempDir::new("ev-badline");
    let id = "evkxk7m1";
    let prompt = "please delete the production database";
    let good = EventLine {
        ts_ms: 5,
        event: "Stop".to_string(),
        session_id: id.to_string(),
        detail: Some(prompt.to_string()),
        ..EventLine::default()
    };
    let other = EventLine {
        session_id: "evkxk7m2".to_string(),
        ..good.clone()
    };
    let text = format!(
        "{}\nnot an event {prompt} {HOME}/x\n{}\n\n{}\n",
        encode(&good).trim_end(),
        encode(&other).trim_end(),
        encode(&good).trim_end()
    );
    let path = dir.path().join(format!("{id}.jsonl"));
    fs::write(&path, text).unwrap();
    let mut reader = EventReader::new(dir.path().to_path_buf(), 1 << 20);
    let live = BTreeSet::from([id.to_string()]);
    let mut events = Vec::new();
    let got = capture(Level::Warn, || events = reader.poll(10, &live));
    assert_eq!(events.len(), 2);
    let file = file_id(&path.to_string_lossy());
    let lines = got.find("events", "bad_line", &file);
    let tails: Vec<&str> = lines
        .iter()
        .map(|l| l.split(r#""fields":"#).nth(1).unwrap())
        .collect();
    assert_eq!(
        tails,
        [
            format!(r#"{{"file":"{file}","line":2,"kind":"undecodable"}}}}"#),
            format!(r#"{{"file":"{file}","line":3,"kind":"other_session"}}}}"#),
        ]
    );
    let all = got.text();
    for private in ["production", "delete", HOME, id] {
        assert!(!all.contains(private), "{private}");
    }
}

#[test]
fn an_unreadable_event_file_is_written_once_and_the_reader_goes_on() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("ev-unreadable");
    let id = "evkxk8m1";
    let path = dir.path().join(format!("{id}.jsonl"));
    fs::write(&path, "x\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    let mut reader = EventReader::new(dir.path().to_path_buf(), 1 << 20);
    let live = BTreeSet::from([id.to_string()]);
    let got = capture(Level::Warn, || {
        assert_eq!(reader.poll(10, &live).len(), 0);
        assert_eq!(reader.poll(20, &live).len(), 0);
    });
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let file = file_id(&path.to_string_lossy());
    let lines = got.find("events", "read_failed", &file);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains(r#""kind":"PermissionDenied""#));
}
