//! Tests for the event line format; `append`'s are in `append`.

use super::*;

mod append;

fn minimal() -> EventLine {
    EventLine {
        ts_ms: 5,
        event: "Stop".into(),
        session_id: "s1".to_string(),
        ..EventLine::default()
    }
}

fn full() -> EventLine {
    EventLine {
        ts_ms: 1_700_000_000_123,
        seq: 7,
        event: "PreToolUse".into(),
        session_id: "abc-123".to_string(),
        agent_id: Some("ag1".to_string()),
        tool: Some("Bash".to_string()),
        tool_use_id: Some("toolu_01".to_string()),
        detail: Some("ls \"a b\"\\".to_string()),
        note: Some("permission_prompt".to_string()),
        error: Some("boom".to_string()),
        source: Some("startup".to_string()),
        background_tasks: 2,
        background_jobs: 1,
        transcript_path: Some("/srv/a/t.jsonl".to_string()),
        file: Some(0x0123_4567_89ab_cdef),
        place: Some(u64::MAX),
    }
}

#[test]
fn a_full_line_has_every_key_in_order_and_no_seq() {
    let line = encode(&full());
    assert_eq!(
        line,
        concat!(
            r#"{"v":1,"ts":1700000000123,"event":"PreToolUse","session":"abc-123","agent":"ag1","#,
            r#""tool":"Bash","tuid":"toolu_01","detail":"ls \"a b\"\\","note":"permission_prompt","#,
            r#""error":"boom","source":"startup","bg":2,"bgj":1,"file":"0123456789abcdef","#,
            r#""place":"ffffffffffffffff","transcript":"/srv/a/t.jsonl"}"#,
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
fn an_empty_optional_text_is_still_written_but_an_empty_tool_is_not() {
    let e = EventLine {
        error: Some(String::new()),
        tool: Some(String::new()),
        ..minimal()
    };
    let line = encode(&e);
    assert!(line.contains(r#""error":"""#), "{line}");
    assert!(!line.contains("tool"), "{line}");
    assert_eq!(decode(&line), Some(EventLine { tool: None, ..e }));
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
            event: "x".into(),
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

/// The `transcript` member `fields` writes for a path of `n` ASCII chars, if it writes one.
fn transcript_member(n: usize) -> Option<String> {
    let e = EventLine {
        transcript_path: Some("t".repeat(n)),
        ..minimal()
    };
    fields(&e)
        .into_iter()
        .find(|(key, _)| *key == "transcript")
        .map(|(_, value)| value)
}

#[test]
fn transcript_is_kept_whole_at_4096_chars_and_left_out_at_4097() {
    assert_eq!(
        transcript_member(4096),
        Some(format!("\"{}\"", "t".repeat(4096)))
    );
    assert_eq!(transcript_member(4097), None);
}

#[test]
fn a_1500_char_transcript_is_neither_cut_nor_lost() {
    let path = format!("/p/{}.jsonl", "d".repeat(1500 - 9));
    let e = EventLine {
        transcript_path: Some(path.clone()),
        ..minimal()
    };
    assert_eq!(decode(&encode(&e)).unwrap().transcript_path, Some(path));
}

#[test]
fn a_transcript_too_wide_for_the_line_is_dropped_not_cut() {
    // 2000 chars of 4 bytes each are within the char limit but not the line's byte limit.
    let e = EventLine {
        transcript_path: Some("𝄞".repeat(2000)),
        ..minimal()
    };
    let line = encode(&e);
    assert!(!line.contains('…'), "{line}");
    assert_eq!(line, encode(&minimal()));
}

/// Sets one string field of a line.
type Setter = fn(&mut EventLine, String);
/// Reads the same field back.
type Getter = fn(&EventLine) -> String;

#[test]
fn event_note_error_and_source_keep_128_chars_and_cut_129() {
    let setters: [(&str, Setter, Getter); 4] = [
        (
            "event",
            |e, s| e.event = s.as_str().into(),
            |e| e.event.name().to_string(),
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

/// The widest line there is: the largest numbers, every token at 128 bytes, and every char of
/// free text a control char, which `quote` writes as six bytes, the most it writes for any.
fn worst() -> EventLine {
    let ctl = |n: usize| "\u{1}".repeat(n);
    let tok = |c: &str| c.repeat(128);
    EventLine {
        ts_ms: u64::MAX,
        seq: 0,
        event: ctl(128).as_str().into(),
        session_id: tok("s"),
        agent_id: Some(tok("a")),
        tool: Some(tok("t")),
        tool_use_id: Some(tok("u")),
        detail: Some(ctl(200)),
        note: Some(ctl(128)),
        error: Some(ctl(128)),
        source: Some(ctl(128)),
        background_tasks: u32::MAX,
        background_jobs: u32::MAX,
        transcript_path: Some(ctl(4096)),
        file: Some(u64::MAX),
        place: Some(u64::MAX),
    }
}

#[test]
fn the_worst_line_drops_detail_and_transcript_and_is_3792_bytes() {
    let line = encode(&worst());
    assert_eq!(line.len(), 3792);
    assert!(line.len() < MAX_LINE);
    assert_eq!(
        decode(&line),
        Some(EventLine {
            detail: None,
            transcript_path: None,
            ..worst()
        })
    );
}

#[test]
fn a_worst_line_without_transcript_drops_only_detail() {
    let e = EventLine {
        transcript_path: Some("\u{1}".repeat(30)),
        ..worst()
    };
    let back = decode(&encode(&e)).unwrap();
    assert_eq!(back.detail, None);
    assert_eq!(back.transcript_path, e.transcript_path);
}

#[test]
fn tokens_of_128_bytes_are_kept_and_others_are_absent() {
    let with = |s: &str| EventLine {
        agent_id: Some(s.to_string()),
        tool: Some(s.to_string()),
        tool_use_id: Some(s.to_string()),
        ..minimal()
    };
    let ok = "a-Z_9".repeat(25) + "xyz";
    assert_eq!(decode(&encode(&with(&ok))), Some(with(&ok)));
    let long = "x".repeat(129);
    for bad in ["", "a/b", "a b", "a\"b", "a…", "é", long.as_str()] {
        let line = encode(&with(bad));
        assert_eq!(line, encode(&minimal()), "{bad:?}");
    }
}

#[test]
fn an_invalid_session_is_written_empty() {
    for bad in ["../x", "a b", ""] {
        let e = EventLine {
            session_id: bad.to_string(),
            ..minimal()
        };
        assert!(encode(&e).contains(r#""session":"""#), "{bad:?}");
    }
    let long = EventLine {
        session_id: "x".repeat(129),
        ..minimal()
    };
    assert_eq!(decode(&encode(&long)).unwrap().session_id, "");
}

#[test]
fn is_token_takes_1_to_128_safe_bytes() {
    assert!(is_token("a"));
    assert!(is_token("AZaz09_-"));
    assert!(is_token(&"x".repeat(128)));
    assert!(!is_token(&"x".repeat(129)));
    assert!(!is_token(""));
    assert!(!is_token("a.b"));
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
fn a_line_without_the_hashes_or_with_a_broken_one_reads_as_before() {
    let before = r#"{"v":1,"ts":5,"event":"Stop","session":"s1"}"#;
    assert_eq!(decode(before), Some(minimal()));
    for bad in [
        r#""""#,
        r#""0123456789abcde""#,
        r#""0123456789abcdef0""#,
        r#""0123456789abcdeg""#,
        r#""+123456789abcdef""#,
        "12",
        "null",
    ] {
        let line =
            format!(r#"{{"v":1,"ts":5,"event":"Stop","session":"s1","file":{bad},"place":{bad}}}"#);
        assert_eq!(decode(&line), Some(minimal()), "{bad}");
    }
    let one =
        r#"{"v":1,"ts":5,"event":"Stop","session":"s1","file":"00000000000000fF","place":"x"}"#;
    let want = EventLine {
        file: Some(255),
        ..minimal()
    };
    assert_eq!(decode(one), Some(want));
}
