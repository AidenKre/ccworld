//! Tests for the event line format and `append`, each file test inside its own `TempDir`.

use super::*;
use crate::testutil::TempDir;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::PathBuf;

fn minimal() -> EventLine {
    EventLine {
        ts_ms: 5,
        event: "Stop".to_string(),
        session_id: "s1".to_string(),
        ..EventLine::default()
    }
}

fn full() -> EventLine {
    EventLine {
        ts_ms: 1_700_000_000_123,
        seq: 7,
        event: "PreToolUse".to_string(),
        session_id: "abc-123".to_string(),
        agent_id: Some("ag1".to_string()),
        tool: Some("Bash".to_string()),
        tool_use_id: Some("toolu_01".to_string()),
        detail: Some("ls \"a b\"\\".to_string()),
        note: Some("permission_prompt".to_string()),
        error: Some("boom".to_string()),
        source: Some("startup".to_string()),
        background_tasks: 2,
        transcript_path: Some("/srv/a/t.jsonl".to_string()),
    }
}

fn own_uid(dir: &TempDir) -> u32 {
    fs::metadata(dir.path()).unwrap().uid()
}

fn lines_of(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn a_full_line_has_every_key_in_order_and_no_seq() {
    let line = encode(&full());
    assert_eq!(
        line,
        concat!(
            r#"{"v":1,"ts":1700000000123,"event":"PreToolUse","session":"abc-123","agent":"ag1","#,
            r#""tool":"Bash","tuid":"toolu_01","detail":"ls \"a b\"\\","note":"permission_prompt","#,
            r#""error":"boom","source":"startup","bg":2,"transcript":"/srv/a/t.jsonl"}"#,
            "\n"
        )
    );
    assert!(!line.contains("seq"));
}

#[test]
fn a_full_line_round_trips_with_seq_zero() {
    let decoded = decode(&encode(&full())).unwrap();
    assert_eq!(decoded, EventLine { seq: 0, ..full() });
}

#[test]
fn a_minimal_line_omits_empty_keys_and_round_trips() {
    let line = encode(&minimal());
    assert_eq!(
        line,
        "{\"v\":1,\"ts\":5,\"event\":\"Stop\",\"session\":\"s1\"}\n"
    );
    assert_eq!(decode(&line), Some(minimal()));
}

#[test]
fn an_empty_optional_string_is_still_written() {
    let e = EventLine {
        tool: Some(String::new()),
        ..minimal()
    };
    let line = encode(&e);
    assert!(line.contains(r#""tool":"""#), "{line}");
    assert_eq!(decode(&line), Some(e));
}

#[test]
fn decode_refuses_junk_and_lines_missing_a_required_key() {
    for line in [
        "",
        "not json",
        "[]",
        "{}",
        r#"{"v":1,"ts":1,"event":"x"}"#,
        r#"{"v":1,"ts":1,"session":"s"}"#,
        r#"{"v":1,"event":"x","session":"s"}"#,
        r#"{"ts":1,"event":"x","session":"s"}"#,
        r#"{"v":1,"ts":-1,"event":"x","session":"s"}"#,
        r#"{"v":1,"ts":1,"event":2,"session":"s"}"#,
        r#"{"v":1,"ts":1,"event":"x","session":null}"#,
    ] {
        assert_eq!(decode(line), None, "{line}");
    }
}

#[test]
fn decode_refuses_any_version_but_one() {
    for v in ["0", "2", "\"1\"", "1.5"] {
        let line = format!(r#"{{"v":{v},"ts":1,"event":"x","session":"s"}}"#);
        assert_eq!(decode(&line), None, "{line}");
    }
    assert!(decode(r#"{"v":1,"ts":1,"event":"x","session":"s"}"#).is_some());
}

#[test]
fn decode_ignores_unknown_keys_and_wrongly_typed_optional_ones() {
    let line =
        r#"{"v":1,"ts":9,"event":"x","session":"s","later":{"a":[1]},"tool":3,"bg":"2","seq":4}"#;
    assert_eq!(
        decode(line),
        Some(EventLine {
            ts_ms: 9,
            event: "x".to_string(),
            session_id: "s".to_string(),
            ..EventLine::default()
        })
    );
}

#[test]
fn decode_reads_bg_up_to_u32_max_and_drops_a_larger_count() {
    let bg = |n: u64| {
        let line = format!(r#"{{"v":1,"ts":1,"event":"x","session":"s","bg":{n}}}"#);
        decode(&line).unwrap().background_tasks
    };
    assert_eq!(bg(u64::from(u32::MAX)), u32::MAX);
    assert_eq!(bg(u64::from(u32::MAX) + 1), 0);
}

#[test]
fn detail_keeps_200_chars_and_cuts_201() {
    let at = |n: usize| {
        let e = EventLine {
            detail: Some("d".repeat(n)),
            ..minimal()
        };
        decode(&encode(&e)).unwrap().detail.unwrap()
    };
    assert_eq!(at(200), "d".repeat(200));
    assert_eq!(at(201), format!("{}…", "d".repeat(199)));
}

#[test]
fn transcript_keeps_1024_chars_and_cuts_1025() {
    let at = |n: usize| {
        let e = EventLine {
            transcript_path: Some("t".repeat(n)),
            ..minimal()
        };
        decode(&encode(&e)).unwrap().transcript_path.unwrap()
    };
    assert_eq!(at(1024), "t".repeat(1024));
    assert_eq!(at(1025), format!("{}…", "t".repeat(1023)));
}

/// Sets one string field of a line.
type Setter = fn(&mut EventLine, String);
/// Reads the same field back.
type Getter = fn(&EventLine) -> String;

#[test]
fn every_other_string_keeps_128_chars_and_cuts_129() {
    let setters: [(&str, Setter, Getter); 8] = [
        ("event", |e, s| e.event = s, |e| e.event.clone()),
        ("session", |e, s| e.session_id = s, |e| e.session_id.clone()),
        (
            "agent",
            |e, s| e.agent_id = Some(s),
            |e| e.agent_id.clone().unwrap(),
        ),
        ("tool", |e, s| e.tool = Some(s), |e| e.tool.clone().unwrap()),
        (
            "tuid",
            |e, s| e.tool_use_id = Some(s),
            |e| e.tool_use_id.clone().unwrap(),
        ),
        ("note", |e, s| e.note = Some(s), |e| e.note.clone().unwrap()),
        (
            "error",
            |e, s| e.error = Some(s),
            |e| e.error.clone().unwrap(),
        ),
        (
            "source",
            |e, s| e.source = Some(s),
            |e| e.source.clone().unwrap(),
        ),
    ];
    for (key, set, get) in setters {
        let at = |n: usize| {
            let mut e = minimal();
            set(&mut e, "o".repeat(n));
            get(&decode(&encode(&e)).unwrap())
        };
        assert_eq!(at(128), "o".repeat(128), "{key}");
        assert_eq!(at(129), format!("{}…", "o".repeat(127)), "{key}");
    }
}

#[test]
fn multibyte_text_is_cut_on_char_boundaries() {
    let e = EventLine {
        detail: Some("é".repeat(201)),
        note: Some("𝄞".repeat(129)),
        ..minimal()
    };
    let back = decode(&encode(&e)).unwrap();
    assert_eq!(back.detail.unwrap(), format!("{}…", "é".repeat(199)));
    assert_eq!(back.note.unwrap(), format!("{}…", "𝄞".repeat(127)));
}

#[test]
fn a_10_kb_detail_still_gives_a_line_under_max_line() {
    let e = EventLine {
        detail: Some("x".repeat(10_000)),
        ..full()
    };
    let line = encode(&e);
    assert!(line.len() < MAX_LINE, "{}", line.len());
    assert!(line.ends_with('\n'));
    assert_eq!(line.matches('\n').count(), 1);
}

/// A line of every field at its limit in 4-byte chars, so the line is far over `MAX_LINE`.
fn widest() -> EventLine {
    let wide = |n: usize| "𝄞".repeat(n);
    EventLine {
        ts_ms: u64::MAX,
        seq: 0,
        event: wide(128),
        session_id: wide(128),
        agent_id: Some(wide(128)),
        tool: Some(wide(128)),
        tool_use_id: Some(wide(128)),
        detail: Some("\u{1}".repeat(200)),
        note: Some(wide(128)),
        error: Some(wide(128)),
        source: Some(wide(128)),
        background_tasks: u32::MAX,
        transcript_path: Some(wide(1024)),
    }
}

#[test]
fn an_oversized_line_drops_detail_then_transcript_then_note_until_it_fits() {
    let line = encode(&widest());
    assert!(line.len() < MAX_LINE, "{}", line.len());
    let back = decode(&line).unwrap();
    assert_eq!(back.detail, None);
    assert_eq!(back.transcript_path, None);
    assert_eq!(back.note, None);
    assert_eq!(
        back,
        EventLine {
            detail: None,
            transcript_path: None,
            note: None,
            ..widest()
        }
    );
}

#[test]
fn control_chars_at_every_limit_drop_up_to_source_and_keep_the_ids() {
    // Each control char is escaped as six bytes, the most any char can take.
    let ctl = |n: usize| "\u{1}".repeat(n);
    let e = EventLine {
        event: ctl(128),
        session_id: ctl(128),
        agent_id: Some(ctl(128)),
        tool: Some(ctl(128)),
        tool_use_id: Some(ctl(128)),
        note: Some(ctl(128)),
        error: Some(ctl(128)),
        source: Some(ctl(128)),
        transcript_path: Some(ctl(1024)),
        ..widest()
    };
    let line = encode(&e);
    assert!(line.len() < MAX_LINE, "{}", line.len());
    let back = decode(&line).unwrap();
    assert_eq!(
        back,
        EventLine {
            detail: None,
            transcript_path: None,
            note: None,
            error: None,
            source: None,
            ..e
        }
    );
}

/// `n` bytes of text in at most 200 chars: 4-byte chars, then ASCII for the rest.
fn bytes_of_text(n: usize) -> String {
    format!("{}{}", "𝄞".repeat(n / 4), "a".repeat(n % 4))
}

#[test]
fn a_line_of_max_line_minus_one_bytes_keeps_detail_and_one_of_max_line_drops_it() {
    let base = EventLine {
        transcript_path: Some("é".repeat(1024)),
        error: Some("𝄞".repeat(128)),
        note: Some("𝄞".repeat(128)),
        source: Some("𝄞".repeat(128)),
        ..minimal()
    };
    let overhead = encode(&base).len() + r#","detail":"""#.len();
    let with_line_of = |total: usize| {
        let detail = bytes_of_text(total - overhead);
        assert!(detail.chars().count() <= 200, "the detail would be cut");
        let e = EventLine {
            detail: Some(detail),
            ..base.clone()
        };
        encode(&e)
    };
    let kept = with_line_of(MAX_LINE - 1);
    assert_eq!(kept.len(), MAX_LINE - 1);
    assert!(decode(&kept).unwrap().detail.is_some());
    let dropped = with_line_of(MAX_LINE);
    assert_eq!(dropped, encode(&base));
}

#[test]
fn session_ids_are_1_to_128_safe_chars() {
    assert!(valid_session_id("a"));
    assert!(valid_session_id("AZaz09_-"));
    assert!(valid_session_id(&"x".repeat(128)));
    assert!(!valid_session_id(&"x".repeat(129)));
    assert!(!valid_session_id(""));
    for bad in ["../x", "a/b", "a.b", ".", "a b", "é", "a\n"] {
        assert!(!valid_session_id(bad), "{bad:?}");
    }
}

#[test]
fn rotated_name_adds_dot_one() {
    assert_eq!(rotated_name("abc"), "abc.jsonl.1");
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
