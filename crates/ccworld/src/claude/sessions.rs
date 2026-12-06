//! Reads Claude Code's session files.
//!
//! Must not know: state rules, pixels.

use crate::{events, sys, text};
use ccworld_json::Value;
use std::collections::BTreeMap;
use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The most bytes read from one session file.
pub const MAX_FILE: u64 = 64 * 1024;

/// The status Claude Code writes in a session file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionStatus {
    /// Running a turn.
    Busy,
    /// Waiting for input.
    Idle,
    /// Waiting on the person, as Claude Code writes it around an approval.
    Waiting,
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
    /// Working directory as written, for building paths; clean it before drawing it.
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
    // Kept as written: Claude Code derives its project directory and settings paths from the
    // raw cwd, so a cleaned one points elsewhere. The fleet cleans it for display.
    let cwd = v.get("cwd")?.as_str()?;
    if text::clean(cwd).is_empty() || !events::valid_session_id(session_id) {
        return None;
    }
    let text_of = |k: &str| v.get(k).and_then(Value::as_str).map(text::clean);
    let status = v.get("status").and_then(Value::as_str).map(|s| match s {
        "busy" => SessionStatus::Busy,
        "idle" => SessionStatus::Idle,
        "waiting" => SessionStatus::Waiting,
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
    SessionReader::default().read(dir)
}

/// How long a file must have sat unchanged before a read of it is trusted again: a rewrite
/// within the clock's granularity of the last one would otherwise go unseen.
const SETTLE: Duration = Duration::from_secs(1);

/// What a file looked like when read: modification time, length and inode.
type Stamp = (Option<SystemTime>, u64, u64);

/// A session file as last read.
#[derive(Debug)]
struct Seen {
    stamp: Stamp,
    read_at: SystemTime,
    file: Option<SessionFile>,
    /// The file was read whole and its text did not parse, as a rewrite caught half way does.
    damaged: bool,
}

impl Seen {
    /// Whether a file that still looks like `stamp` is surely the one read: its stamp is the
    /// same and the read came [`SETTLE`] after its last change.
    fn holds(&self, stamp: Stamp) -> bool {
        self.stamp == stamp
            && stamp
                .0
                .and_then(|m| self.read_at.duration_since(m).ok())
                .is_some_and(|age| age >= SETTLE)
    }
}

/// Reads the session directory as [`read_sessions`] does, but opens only the files that
/// changed since the last read: a poll of a quiet directory is one `stat` per file, where
/// reading is four calls and a parse.
#[derive(Debug, Default)]
pub struct SessionReader {
    seen: BTreeMap<String, Seen>,
}

impl SessionReader {
    /// The sessions in `dir` as [`read_sessions`] gives them, except that a file whose text
    /// fails to parse, or is cut inside a character, shows its last good content once more.
    /// A file over the size cap, or naming another pid, is skipped at once. A file gone from
    /// `dir` is forgotten.
    pub fn read(&mut self, dir: &Path) -> Vec<SessionFile> {
        let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
        let mut next = BTreeMap::new();
        let mut found = Vec::new();
        for entry in entries {
            let name = entry.file_name();
            let Some(stem) = name.to_str().and_then(|n| n.strip_suffix(".json")) else {
                continue;
            };
            // Only digits name a pid file; this keeps the `.key` secrets and strays unopened.
            if !stem.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let path = entry.path();
            let Some(meta) = std::fs::metadata(&path).ok().filter(Metadata::is_file) else {
                continue;
            };
            let stamp = (meta.modified().ok(), meta.len(), meta.ino());
            let before = self.seen.remove(stem);
            let (seen, last) = match before {
                Some(s) if s.holds(stamp) => (s, None),
                other => {
                    // Bytes that are not UTF-8 are a rewrite cut inside a character: as damaged
                    // as text that fails to parse.
                    let bytes = sys::read_capped_bytes(&path, MAX_FILE).ok().flatten();
                    let parsed = bytes
                        .as_deref()
                        .map(|b| std::str::from_utf8(b).ok().and_then(parse_session));
                    let damaged = parsed.as_ref().is_some_and(Option::is_none);
                    let file = parsed.flatten().filter(|s| s.pid.to_string() == stem);
                    let last = other.and_then(|s| s.file);
                    (
                        Seen {
                            stamp,
                            read_at: SystemTime::now(),
                            file,
                            damaged,
                        },
                        last,
                    )
                }
            };
            // A file caught mid-rewrite fails to parse; its last good content stands in for
            // this one read so the session's trackers are not dropped. The failed read is what
            // is remembered, so a file that stays damaged is dropped at the next read. Only a
            // parse failure earns this: a file past the size cap or naming another pid is
            // skipped at once, as R10 says (docs/decisions/0015).
            let stand_in = if seen.damaged { last } else { None };
            found.extend(seen.file.clone().or(stand_in));
            next.insert(stem.to_owned(), seen);
        }
        self.seen = next;
        found.sort_by_key(|s| s.pid);
        found
    }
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
        assert_eq!(with("waiting"), Some(SessionStatus::Waiting));
        assert_eq!(with("starting"), Some(SessionStatus::Other));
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
    fn cwd_keeps_the_bytes_a_path_lookup_needs() {
        let dir = TempDir::new("sess-cwd");
        // A combining accent: display cleaning drops it, but Claude Code's directory name
        // keeps one `-` for it.
        let raw = "/w/Cafe\u{301}";
        let json = format!(r#"{{"pid":7,"sessionId":"a","cwd":"{raw}"}}"#);
        let s = parse_session(&json).unwrap();
        assert_eq!(s.cwd, PathBuf::from(raw));
        dir.write("projects/-w-Cafe-/a.jsonl", "{}");
        let found = transcript_candidates(&dir.path().join("projects"), &s.cwd, "a");
        assert!(found.iter().any(|p| p.is_file()), "{found:?}");
    }

    #[test]
    fn external_text_is_cleaned() {
        let s = parse_session(
            "{\"pid\":7,\"sessionId\":\"a\",\"cwd\":\"/s\\u001b[31mx\\u0007\",\
             \"name\":\"a\\u001b[0mb\\u0000\",\"nameSource\":\"u\\u0007\"}",
        )
        .unwrap();
        assert_eq!(s.cwd, PathBuf::from("/s\u{1b}[31mx\u{7}"));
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

    /// A session file for pid 7 named `name`.
    fn named(name: &str) -> String {
        format!(r#"{{"pid":7,"sessionId":"a","cwd":"/s","name":"{name}"}}"#)
    }

    /// Writes `text` to `7.json` and sets its modification time to `at`.
    fn write_at(dir: &TempDir, text: &str, at: SystemTime) {
        dir.write("7.json", text);
        let file = fs::OpenOptions::new()
            .write(true)
            .open(dir.path().join("7.json"))
            .unwrap();
        file.set_modified(at).unwrap();
    }

    fn name_of(reader: &mut SessionReader, dir: &TempDir) -> Option<String> {
        reader.read(dir.path()).pop().and_then(|s| s.name)
    }

    #[test]
    fn a_file_unchanged_since_a_settled_read_is_not_read_again() {
        let dir = TempDir::new("sess4");
        let old = SystemTime::now() - Duration::from_secs(60);
        write_at(&dir, &named("aa"), old);
        let mut reader = SessionReader::default();
        assert_eq!(name_of(&mut reader, &dir).as_deref(), Some("aa"));
        write_at(&dir, &named("bb"), old);
        assert_eq!(name_of(&mut reader, &dir).as_deref(), Some("aa"));
    }

    #[test]
    fn a_new_modification_time_or_length_is_read_again() {
        let dir = TempDir::new("sess5");
        let old = SystemTime::now() - Duration::from_secs(60);
        write_at(&dir, &named("aa"), old);
        let mut reader = SessionReader::default();
        assert_eq!(name_of(&mut reader, &dir).as_deref(), Some("aa"));
        write_at(&dir, &named("bb"), old + Duration::from_secs(1));
        assert_eq!(name_of(&mut reader, &dir).as_deref(), Some("bb"));
        write_at(&dir, &named("ccc"), old + Duration::from_secs(1));
        assert_eq!(name_of(&mut reader, &dir).as_deref(), Some("ccc"));
    }

    #[test]
    fn a_file_changed_a_moment_ago_is_read_every_time() {
        let dir = TempDir::new("sess6");
        let now = SystemTime::now();
        write_at(&dir, &named("aa"), now);
        let mut reader = SessionReader::default();
        assert_eq!(name_of(&mut reader, &dir).as_deref(), Some("aa"));
        write_at(&dir, &named("bb"), now);
        assert_eq!(name_of(&mut reader, &dir).as_deref(), Some("bb"));
    }

    #[test]
    fn a_file_caught_mid_rewrite_keeps_its_last_content_for_one_read() {
        let dir = TempDir::new("sess8");
        let old = SystemTime::now() - Duration::from_secs(60);
        write_at(&dir, &named("aa"), old);
        let mut reader = SessionReader::default();
        assert_eq!(name_of(&mut reader, &dir).as_deref(), Some("aa"));
        write_at(&dir, "{\"pid\":7,", old + Duration::from_secs(1));
        assert_eq!(name_of(&mut reader, &dir).as_deref(), Some("aa"));
        assert_eq!(reader.read(dir.path()).len(), 0, "still damaged");
        write_at(&dir, &named("bb"), old + Duration::from_secs(2));
        assert_eq!(name_of(&mut reader, &dir).as_deref(), Some("bb"));
    }

    #[test]
    fn a_file_cut_inside_a_multibyte_character_keeps_its_last_content_for_one_read() {
        let dir = TempDir::new("sess10");
        let old = SystemTime::now() - Duration::from_secs(60);
        write_at(&dir, &named("aö"), old);
        let mut reader = SessionReader::default();
        assert_eq!(name_of(&mut reader, &dir).as_deref(), Some("aö"));
        let mut cut = named("aö").into_bytes();
        let end = cut.iter().position(|&b| b == 0xC3).unwrap() + 1;
        cut.truncate(end);
        fs::write(dir.path().join("7.json"), &cut).unwrap();
        let file = fs::OpenOptions::new()
            .write(true)
            .open(dir.path().join("7.json"))
            .unwrap();
        file.set_modified(old + Duration::from_secs(1)).unwrap();
        assert_eq!(name_of(&mut reader, &dir).as_deref(), Some("aö"));
        assert_eq!(reader.read(dir.path()).len(), 0, "still damaged");
    }

    #[test]
    fn a_file_that_grows_past_the_cap_or_changes_its_pid_is_skipped_at_once() {
        let dir = TempDir::new("sess9");
        let old = SystemTime::now() - Duration::from_secs(60);
        write_at(&dir, &named("aa"), old);
        let mut reader = SessionReader::default();
        assert_eq!(name_of(&mut reader, &dir).as_deref(), Some("aa"));
        write_at(&dir, &padded(7, 65_537), old + Duration::from_secs(1));
        assert_eq!(reader.read(dir.path()).len(), 0, "over the cap");
        write_at(&dir, &named("aa"), old + Duration::from_secs(2));
        assert_eq!(name_of(&mut reader, &dir).as_deref(), Some("aa"));
        write_at(&dir, &padded(8, 100), old + Duration::from_secs(3));
        assert_eq!(reader.read(dir.path()).len(), 0, "another pid");
    }

    #[test]
    fn a_file_gone_from_the_directory_is_dropped() {
        let dir = TempDir::new("sess7");
        let old = SystemTime::now() - Duration::from_secs(60);
        write_at(&dir, &named("aa"), old);
        let mut reader = SessionReader::default();
        assert_eq!(reader.read(dir.path()).len(), 1);
        fs::remove_file(dir.path().join("7.json")).unwrap();
        assert_eq!(reader.read(dir.path()).len(), 0);
        write_at(&dir, &named("bb"), old);
        assert_eq!(name_of(&mut reader, &dir).as_deref(), Some("bb"));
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
