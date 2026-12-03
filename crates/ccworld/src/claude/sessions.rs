//! Reads Claude Code's session files.
//!
//! Must not know: state rules, pixels.

use crate::{events, sys, text};
use ccworld_json::Value;
use std::path::{Path, PathBuf};

/// The most bytes read from one session file.
pub const MAX_FILE: u64 = 64 * 1024;

/// The status Claude Code writes in a session file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionStatus {
    /// Running a turn.
    Busy,
    /// Waiting for input.
    Idle,
    /// Any other value.
    Other,
}

/// One session file, with fields absent from the file as `None`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionFile {
    /// Process id.
    pub pid: u32,
    /// Session id.
    pub session_id: String,
    /// Working directory.
    pub cwd: PathBuf,
    /// Name given to the session.
    pub name: Option<String>,
    /// Where the name came from.
    pub name_source: Option<String>,
    /// Status as written.
    pub status: Option<SessionStatus>,
    /// Start time in milliseconds since the epoch.
    pub started_at_ms: Option<u64>,
    /// Time of the last status change in milliseconds since the epoch.
    pub status_updated_at_ms: Option<u64>,
}

/// Reads one session file's text; `None` unless it is a JSON object with a positive `pid`, a
/// `sessionId` that may name a file, and a `cwd`.
///
/// Every other field is optional and a wrongly typed one counts as absent.
#[must_use]
pub fn parse_session(text: &str) -> Option<SessionFile> {
    let v = ccworld_json::parse(text).ok()?;
    let pid = u32::try_from(v.get("pid")?.as_u64()?)
        .ok()
        .filter(|&p| p > 0)?;
    let session_id = v.get("sessionId")?.as_str()?;
    let cwd = text::clean(v.get("cwd")?.as_str()?);
    if cwd.is_empty() || !events::valid_session_id(session_id) {
        return None;
    }
    let text_of = |k: &str| v.get(k).and_then(Value::as_str).map(text::clean);
    let status = v.get("status").and_then(Value::as_str).map(|s| match s {
        "busy" => SessionStatus::Busy,
        "idle" => SessionStatus::Idle,
        _ => SessionStatus::Other,
    });
    Some(SessionFile {
        pid,
        session_id: session_id.to_owned(),
        cwd: PathBuf::from(cwd),
        name: text_of("name"),
        name_source: text_of("nameSource"),
        status,
        started_at_ms: v.get("startedAt").and_then(Value::as_u64),
        status_updated_at_ms: v.get("statusUpdatedAt").and_then(Value::as_u64),
    })
}

/// Reads every `<pid>.json` in `dir`, sorted by pid.
///
/// Other names (the `.key` secrets among them) are never opened. A file that is unreadable,
/// too large, not a regular file, damaged, or whose `pid` differs from its name is skipped.
#[must_use]
pub fn read_sessions(dir: &Path) -> Vec<SessionFile> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<SessionFile> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name();
            let stem = name.to_str()?.strip_suffix(".json")?;
            // Only digits name a pid file; this keeps the `.key` secrets and strays unopened.
            if !stem.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let text = sys::read_capped(&entry.path(), MAX_FILE).ok()??;
            parse_session(&text).filter(|s| s.pid.to_string() == stem)
        })
        .collect();
    found.sort_by_key(|s| s.pid);
    found
}

/// The two places Claude Code may keep a session's transcript under `projects_dir`.
///
/// The first turns `/` and `.` of `cwd` into `-`; the second turns every character outside
/// `[A-Za-z0-9-]` into `-`. Which one Claude Code uses for other characters is not verified,
/// so the caller tries both. `session_id` must already have passed
/// [`events::valid_session_id`].
#[must_use]
pub fn transcript_candidates(projects_dir: &Path, cwd: &Path, session_id: &str) -> [PathBuf; 2] {
    let cwd = cwd.to_string_lossy();
    let file = format!("{session_id}.jsonl");
    let make = |keep: fn(char) -> bool| {
        let dir: String = cwd.chars().map(|c| if keep(c) { c } else { '-' }).collect();
        projects_dir.join(dir).join(&file)
    };
    [
        make(|c| c != '/' && c != '.'),
        make(|c| c.is_ascii_alphanumeric() || c == '-'),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;
    use std::fs;

    const CURRENT: &str = r#"{"pid":123,"sessionId":"s-1","cwd":"/srv/a","startedAt":1700000000000,
        "procStart":"x","name":"ship","nameSource":"user","status":"busy","updatedAt":5,
        "statusUpdatedAt":1700000005000,"future":{"a":[1]}}"#;

    #[test]
    fn current_file_parses_every_field() {
        let s = parse_session(CURRENT).unwrap();
        assert_eq!(s.pid, 123);
        assert_eq!(s.session_id, "s-1");
        assert_eq!(s.cwd, PathBuf::from("/srv/a"));
        assert_eq!(s.name.as_deref(), Some("ship"));
        assert_eq!(s.name_source.as_deref(), Some("user"));
        assert_eq!(s.status, Some(SessionStatus::Busy));
        assert_eq!(s.started_at_ms, Some(1_700_000_000_000));
        assert_eq!(s.status_updated_at_ms, Some(1_700_000_005_000));
    }

    #[test]
    fn old_file_leaves_newer_fields_absent() {
        let s = parse_session(r#"{"pid":7,"sessionId":"a","cwd":"/srv/b","startedAt":9}"#).unwrap();
        assert_eq!(s.name, None);
        assert_eq!(s.name_source, None);
        assert_eq!(s.status, None);
        assert_eq!(s.status_updated_at_ms, None);
        assert_eq!(s.started_at_ms, Some(9));
    }

    #[test]
    fn status_values_map() {
        let with = |st: &str| {
            parse_session(&format!(
                r#"{{"pid":7,"sessionId":"a","cwd":"/s","status":"{st}"}}"#
            ))
            .unwrap()
            .status
        };
        assert_eq!(with("idle"), Some(SessionStatus::Idle));
        assert_eq!(with("busy"), Some(SessionStatus::Busy));
        assert_eq!(with("waiting"), Some(SessionStatus::Other));
    }

    #[test]
    fn damaged_files_are_none() {
        for bad in [
            CURRENT.get(..40).unwrap(),
            r#"{"pid":"123","sessionId":"a","cwd":"/s"}"#,
            r#"{"pid":123,"cwd":"/s"}"#,
            r#"{"pid":123,"sessionId":"../x","cwd":"/s"}"#,
            r#"{"pid":-4,"sessionId":"a","cwd":"/s"}"#,
            r#"{"pid":0,"sessionId":"a","cwd":"/s"}"#,
            r#"{"pid":4294967296,"sessionId":"a","cwd":"/s"}"#,
            r#"{"pid":5,"sessionId":"a"}"#,
            r#"{"pid":5,"sessionId":"a","cwd":""}"#,
            "[]",
            "",
        ] {
            assert_eq!(parse_session(bad), None, "{bad}");
        }
    }

    #[test]
    fn read_sessions_keeps_only_whole_matching_files() {
        let dir = TempDir::new("sess");
        dir.write("123.json", CURRENT);
        fs::create_dir(dir.path().join("123.abcd.key")).unwrap();
        dir.write("x.json", CURRENT);
        dir.write("456.json", "{ damaged");
        dir.write("789.json", &CURRENT.replace("123", "790"));
        dir.write("5.json", &padded(5, 65_537));
        std::os::unix::fs::symlink("/dev/zero", dir.path().join("6.json")).unwrap();
        let got = read_sessions(dir.path());
        assert_eq!(got.iter().map(|s| s.pid).collect::<Vec<_>>(), [123]);
    }

    /// A valid session file for `pid` of exactly `len` bytes.
    fn padded(pid: u32, len: usize) -> String {
        let head = format!(r#"{{"pid":{pid},"sessionId":"a","cwd":"/s","name":""#);
        let tail = r#""}"#;
        let fill = "n".repeat(len - head.len() - tail.len());
        format!("{head}{fill}{tail}")
    }

    #[test]
    fn size_limit_is_64_kib_inclusive() {
        assert_eq!(MAX_FILE, 65_536);
        let dir = TempDir::new("sess3");
        dir.write("5.json", &padded(5, 65_536));
        dir.write("6.json", &padded(6, 65_537));
        let pids: Vec<u32> = read_sessions(dir.path()).iter().map(|s| s.pid).collect();
        assert_eq!(pids, [5]);
    }

    #[test]
    fn external_text_is_cleaned() {
        let s = parse_session(
            "{\"pid\":7,\"sessionId\":\"a\",\"cwd\":\"/s\\u001b[31mx\\u0007\",\
             \"name\":\"a\\u001b[0mb\\u0000\",\"nameSource\":\"u\\u0007\"}",
        )
        .unwrap();
        assert_eq!(s.cwd, PathBuf::from("/s[31mx"));
        assert_eq!(s.name.as_deref(), Some("a[0mb"));
        assert_eq!(s.name_source.as_deref(), Some("u"));
        let empty = r#"{"pid":7,"sessionId":"a","cwd":"\u001b\u0007"}"#;
        assert_eq!(parse_session(empty), None);
    }

    #[test]
    fn read_sessions_sorts_by_pid_and_survives_a_missing_dir() {
        let dir = TempDir::new("sess2");
        for pid in [30, 4, 200] {
            let t = CURRENT.replace("123", &pid.to_string());
            dir.write(&format!("{pid}.json"), &t);
        }
        let pids: Vec<u32> = read_sessions(dir.path()).iter().map(|s| s.pid).collect();
        assert_eq!(pids, [4, 30, 200]);
        assert_eq!(read_sessions(&dir.path().join("none")).len(), 0);
    }

    #[test]
    fn transcript_candidates_apply_both_rules() {
        let p = Path::new("/p");
        let [a, b] = transcript_candidates(p, Path::new("/srv/a/my.app"), "s1");
        assert_eq!(a, PathBuf::from("/p/-srv-a-my-app/s1.jsonl"));
        assert_eq!(b, a);
        let [a, b] = transcript_candidates(p, Path::new("/srv/my dir_x"), "s1");
        assert_eq!(a, PathBuf::from("/p/-srv-my dir_x/s1.jsonl"));
        assert_eq!(b, PathBuf::from("/p/-srv-my-dir-x/s1.jsonl"));
    }
}
