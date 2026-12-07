//! Tests for `sessions`, each inside its own `TempDir`.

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

#[test]
fn session_ids_are_those_of_whole_files_and_a_missing_dir_is_an_error() {
    let dir = TempDir::new("sess-ids");
    dir.write("4.json", r#"{"pid":4,"sessionId":"live-a","cwd":"/s"}"#);
    dir.write("5.json", r#"{"pid":5,"sessionId":"live-b","cwd":"/s"}"#);
    dir.write("6.json", "{ damaged");
    dir.write(
        "live-c.json",
        r#"{"pid":7,"sessionId":"live-c","cwd":"/s"}"#,
    );
    let got = session_ids(dir.path()).unwrap();
    let want = BTreeSet::from(["live-a".to_string(), "live-b".to_string()]);
    assert_eq!(got, want);
    let empty = TempDir::new("sess-ids-empty");
    assert_eq!(session_ids(empty.path()).unwrap(), BTreeSet::new());
    assert!(session_ids(&dir.path().join("none")).is_err());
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
fn a_file_that_could_not_be_opened_is_read_again() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("sess8");
    let old = SystemTime::now() - Duration::from_secs(60);
    write_at(&dir, &named("aa"), old);
    let path = dir.path().join("7.json");
    let mut reader = SessionReader::default();
    // A mode change leaves modification time, length and inode as they were. Root opens a
    // mode 0o000 file anyway, so this test needs an unprivileged user, as CI runs it.
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    let locked = reader.read(dir.path()).len();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(locked, 0);
    let pids: Vec<u32> = reader.read(dir.path()).iter().map(|s| s.pid).collect();
    assert_eq!(pids, [7], "a passing open error must not hide the session");
}

#[test]
fn a_session_read_before_stays_listed_through_repeated_open_errors() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("sess11");
    let old = SystemTime::now() - Duration::from_secs(60);
    write_at(&dir, &named("aa"), old);
    let path = dir.path().join("7.json");
    let mut reader = SessionReader::default();
    assert_eq!(reader.read(dir.path()).len(), 1);
    // A new length changes the stamp, so the next read opens the file and fails.
    write_at(&dir, &named("bbb"), old + Duration::from_secs(1));
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    for _ in 0..3 {
        assert_eq!(name_of(&mut reader, &dir).as_deref(), Some("aa"));
    }
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(name_of(&mut reader, &dir).as_deref(), Some("bbb"));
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
