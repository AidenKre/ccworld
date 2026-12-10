//! Tests for the reply counts of a transcript, on lines written by hand.

use super::*;

/// 2026-01-02T03:04:05Z.
const T: u64 = 1_767_323_045_000;

/// An `assistant` line of reply `id` with `usage` as written.
fn line(id: &str, usage: &str) -> String {
    format!(
        r#"{{"type":"assistant","isSidechain":false,"cwd":"/work/alpha","timestamp":"2026-01-02T03:04:05.000Z","message":{{"id":"{id}","model":"claude-x","usage":{usage}}}}}"#
    )
}

fn usage(input: u64, write: u64, read: u64, output: u64) -> String {
    format!(
        r#"{{"input_tokens":{input},"cache_creation_input_tokens":{write},"cache_read_input_tokens":{read},"output_tokens":{output}}}"#
    )
}

fn sidechain(line: &str) -> String {
    line.replace(r#""isSidechain":false"#, r#""isSidechain":true"#)
}

fn counts(input: u64, cache_write: u64, cache_read: u64, output: u64) -> Counts {
    Counts {
        input,
        cache_write,
        cache_read,
        output,
    }
}

/// A reader of a session's own file that is past its first request.
fn started() -> ReplyReader {
    let state = StreamState {
        first_seen_main: true,
        first_seen_sidechain: false,
    };
    ReplyReader::new(false, state)
}

#[test]
fn exactly_half_from_the_cache_is_not_cold_and_one_token_less_is() {
    assert_eq!(is_cold(&counts(3, 7, 10, 99)), Some(false));
    assert_eq!(is_cold(&counts(4, 7, 10, 99)), Some(true));
    assert_eq!(is_cold(&counts(3, 8, 10, 99)), Some(true));
    assert_eq!(is_cold(&counts(0, 0, 1, 0)), Some(false));
    assert_eq!(is_cold(&counts(1, 0, 0, 0)), Some(true));
}

#[test]
fn a_request_with_no_input_is_neither_cold_nor_warm() {
    assert_eq!(is_cold(&counts(0, 0, 0, 500)), None);
    let reply = started().line(&line("msg_01", &usage(0, 0, 0, 5)));
    assert_eq!(reply.map(|r| r.cold), Some(None));
}

#[test]
fn a_current_transcript_gives_each_reply_once_with_all_four_kinds() {
    let nested = r#"{"input_tokens":2,"cache_creation_input_tokens":3,"cache_read_input_tokens":5,"output_tokens":7,"cache_creation":{"ephemeral_1h_input_tokens":3},"service_tier":"standard"}"#;
    let lines = [
        r#"{"type":"user","timestamp":"2026-01-02T03:04:00.000Z","message":{"content":"hello"}}"#
            .to_owned(),
        line("msg_01", nested),
        line("msg_01", nested),
        r#"{"type":"user","message":{"content":[{"type":"tool_result"}]}}"#.to_owned(),
        line("msg_01", nested),
        line("msg_02", &usage(11, 13, 17, 19)),
    ];
    let mut reader = ReplyReader::new(false, StreamState::default());
    let replies: Vec<Reply> = lines.iter().filter_map(|l| reader.line(l)).collect();
    let first = Reply {
        id: "msg_01".to_owned(),
        ts_ms: T,
        counts: counts(2, 3, 5, 7),
        cold: None,
        subagent: false,
        top_up: false,
        cwd_folder: Some("alpha".to_owned()),
        cwd: Some("/work/alpha".to_owned()),
        model: Some("claude-x".to_owned()),
    };
    let second = Reply {
        id: "msg_02".to_owned(),
        counts: counts(11, 13, 17, 19),
        cold: Some(true),
        ..first.clone()
    };
    assert_eq!(replies, [first, second]);
    assert!(reader.state().first_seen_main);
    assert!(!reader.state().first_seen_sidechain);
}

#[test]
fn a_later_line_of_a_reply_with_more_tokens_tops_it_up_by_the_increase() {
    let mut reader = started();
    reader.line(&line("msg_01", &usage(10, 20, 30, 1)));
    let more = reader.line(&line("msg_01", &usage(10, 23, 29, 41)));
    let more = more.map(|r| (r.counts, r.top_up, r.cold, r.id));
    let increase = counts(0, 3, 0, 40);
    assert_eq!(more, Some((increase, true, None, "msg_01".to_owned())));
    // The most seen of each kind counts, so a dip and a return add nothing.
    assert_eq!(reader.line(&line("msg_01", &usage(10, 23, 30, 41))), None);
    let again = reader.line(&line("msg_01", &usage(12, 23, 30, 41)));
    assert_eq!(again.map(|r| r.counts), Some(counts(2, 0, 0, 0)));
}

#[test]
fn a_reply_seen_again_after_another_is_not_counted_again() {
    let mut reader = started();
    let first = line("msg_00", &usage(1, 0, 0, 1));
    assert!(reader.line(&first).is_some());
    for n in 1..32 {
        assert!(
            reader
                .line(&line(&format!("msg_{n:02}"), &usage(1, 0, 0, 1)))
                .is_some()
        );
    }
    assert_eq!(reader.line(&line("msg_00", &usage(9, 9, 9, 9))), None);
    // Only the latest 32 are remembered.
    assert!(reader.line(&line("msg_32", &usage(1, 0, 0, 1))).is_some());
    assert_eq!(reader.line(&first).map(|r| r.top_up), Some(false));
}

#[test]
fn the_first_request_of_a_subagent_file_is_left_out_of_the_cold_share() {
    let mut reader = ReplyReader::new(true, StreamState::default());
    let one = reader.line(&sidechain(&line("msg_01", &usage(9, 0, 0, 1))));
    assert_eq!(one.map(|r| (r.cold, r.subagent)), Some((None, true)));
    let two = reader.line(&sidechain(&line("msg_02", &usage(9, 0, 0, 1))));
    assert_eq!(two.map(|r| (r.cold, r.subagent)), Some((Some(true), true)));
    // A subagent file is one stream whatever its lines say.
    let three = reader.line(&line("msg_03", &usage(0, 0, 9, 1)));
    assert_eq!(
        three.map(|r| (r.cold, r.subagent)),
        Some((Some(false), true))
    );
}

#[test]
fn an_old_transcript_tracks_its_inline_sidechain_apart() {
    // Older Claude Code wrote no cache fields on some replies and put subagents inline.
    let old = r#"{"input_tokens":4,"output_tokens":6}"#;
    let mut reader = ReplyReader::new(false, StreamState::default());
    let main = reader.line(&line("msg_01", old));
    assert_eq!(
        main.map(|r| (r.counts, r.cold, r.subagent)),
        Some((counts(4, 0, 0, 6), None, false))
    );
    let side = reader.line(&sidechain(&line("msg_02", old)));
    assert_eq!(side.map(|r| (r.cold, r.subagent)), Some((None, true)));
    let state = reader.state();
    assert!(state.first_seen_main && state.first_seen_sidechain);

    let mut resumed = ReplyReader::new(false, state);
    for (id, text) in [
        ("msg_03", line("msg_03", old)),
        ("msg_04", sidechain(&line("msg_04", old))),
    ] {
        let reply = resumed.line(&text);
        assert_eq!(
            reply.map(|r| (r.id, r.cold)),
            Some((id.to_owned(), Some(true)))
        );
    }
}

#[test]
fn damaged_fields_count_nothing() {
    let bad = r#"{"input_tokens":"12","cache_creation_input_tokens":-3,"cache_read_input_tokens":null,"output_tokens":8}"#;
    let reply = started().line(&line("msg_01", bad));
    assert_eq!(reply.map(|r| r.counts), Some(counts(0, 0, 0, 8)));
    let empty = started().line(&line("msg_02", "{}"));
    assert_eq!(empty.map(|r| r.counts), Some(counts(0, 0, 0, 0)));
}

#[test]
fn lines_that_are_no_request_give_nothing_and_do_not_use_up_the_first() {
    let good = line("msg_01", &usage(5, 0, 0, 1));
    let cut = good.trim_end_matches('}');
    let lines = [
        String::new(),
        "not json".to_owned(),
        cut.to_owned(),
        good.replace(r#""type":"assistant""#, r#""type":"user""#),
        good.replace(r#""model":"claude-x""#, r#""model":"<synthetic>""#),
        good.replace(
            r#""isSidechain""#,
            r#""isApiErrorMessage":true,"isSidechain""#,
        ),
        line("msg_01", "null"),
        line("msg_01", "7"),
        r#"{"type":"assistant","timestamp":"2026-01-02T03:04:05.000Z"}"#.to_owned(),
    ];
    let mut reader = ReplyReader::new(false, StreamState::default());
    for text in &lines {
        assert_eq!(reader.line(text), None, "{text}");
    }
    assert_eq!(reader.state(), StreamState::default());
    assert_eq!(reader.line(&good).map(|r| r.cold), Some(None));
}

#[test]
fn a_request_without_an_id_or_a_time_is_skipped_but_was_the_first() {
    let good = line("msg_01", &usage(5, 0, 0, 1));
    for damaged in [
        good.replace(r#""id":"msg_01","#, ""),
        good.replace(r#""id":"msg_01""#, r#""id":4"#),
        good.replace("2026-01-02T03:04:05.000Z", "yesterday"),
        good.replace(r#""timestamp""#, r#""at""#),
    ] {
        let mut reader = ReplyReader::new(false, StreamState::default());
        assert_eq!(reader.line(&damaged), None, "{damaged}");
        let next = reader.line(&line("msg_02", &usage(5, 0, 0, 1)));
        assert_eq!(next.map(|r| r.cold), Some(Some(true)), "{damaged}");
    }
}

#[test]
fn the_folder_is_the_last_part_of_the_working_directory() {
    let folder = |cwd: &str| {
        let text = line("msg_01", "{}").replace(r#""cwd":"/work/alpha","#, cwd);
        started().line(&text).and_then(|r| r.cwd_folder)
    };
    assert_eq!(folder(r#""cwd":"/work/beta/","#), Some("beta".to_owned()));
    assert_eq!(folder(r#""cwd":"/","#), None);
    assert_eq!(folder(r#""cwd":"","#), None);
    assert_eq!(folder(r#""cwd":3,"#), None);
    assert_eq!(folder(""), None);
}

#[test]
fn a_reply_names_its_model_as_the_transcript_does_and_none_when_it_names_none() {
    let model = |text: String| started().line(&text).map(|r| r.model);
    let plain = line("msg_01", &usage(1, 0, 0, 1));
    let named = plain.replace("claude-x", r"claude-y-2\u0007");
    assert_eq!(model(named), Some(Some("claude-y-2".to_owned())));
    assert_eq!(
        model(plain.replace(r#""model":"claude-x","#, "")),
        Some(None)
    );
    assert_eq!(model(plain.replace("claude-x", r"\u0007")), Some(None));
    assert_eq!(model(plain.replace(r#""claude-x""#, "7")), Some(None));
}

#[test]
fn a_model_name_too_long_or_of_other_characters_is_no_model() {
    let model = |name: &str| {
        let text = line("msg_01", &usage(1, 0, 0, 1)).replace("claude-x", name);
        started().line(&text).map(|r| r.model)
    };
    let longest = "a".repeat(MAX_MODEL_NAME);
    assert_eq!(model(&longest), Some(Some(longest.clone())));
    assert_eq!(model(&format!("{longest}b")), Some(None));
    assert_eq!(model(&"m".repeat(4 << 20)), Some(None));
    let every = "Az09._:@/-";
    assert_eq!(model(every), Some(Some(every.to_owned())));
    for refused in ["claude x", "claude?", "claudé", "a,b", "a+b"] {
        assert_eq!(model(refused), Some(None), "{refused}");
    }
}

#[test]
fn a_model_name_is_one_to_sixty_four_bytes_of_the_allowed_characters() {
    assert_eq!(MAX_MODEL_NAME, 64);
    assert!(!is_model_name(""));
    assert!(is_model_name("x"));
    assert!(is_model_name(&"9".repeat(64)));
    assert!(!is_model_name(&"9".repeat(65)));
    for b in 0..=u8::MAX {
        let name = char::from(b).to_string();
        let allowed = b.is_ascii_alphanumeric() || b"._:@/-".contains(&b);
        assert_eq!(is_model_name(&name), allowed, "{b}");
    }
}

/// A `compact_boundary` line as `claude::transcript` reads it; `meta` is its
/// `compactMetadata` member, or nothing.
fn boundary(meta: &str, time: &str) -> String {
    format!(
        r#"{{"parentUuid":null,"type":"system","subtype":"compact_boundary","content":"Conversation compacted","isMeta":false,"timestamp":"{time}","uuid":"c1","level":"info"{meta}}}"#
    )
}

#[test]
fn a_compaction_is_known_by_its_mark_and_its_time() {
    let meta = r#","compactMetadata":{"trigger":"manual","preTokens":150000}"#;
    let mark = compaction(&boundary(meta, "2026-01-02T03:04:05.000Z"));
    assert_eq!(
        mark,
        Some(Compaction {
            key: r#"compact_boundary 2026-01-02T03:04:05.000Z {"trigger":"manual","preTokens":150000}"#
                .to_owned(),
            ts_ms: T,
        })
    );
    let other = compaction(&boundary(meta, "2026-01-02T03:04:06.000Z"));
    assert_ne!(other.map(|m| m.key), mark.map(|m| m.key));
}

#[test]
fn a_line_that_is_not_a_whole_compaction_mark_is_not_counted() {
    let meta = r#","compactMetadata":{"trigger":"auto"}"#;
    let time = "2026-01-02T03:04:05.000Z";
    let unmarked = [
        boundary("", time),
        boundary(r#","compactMetadata":"auto""#, time),
        boundary(meta, "yesterday"),
        boundary(meta, time).replace(r#""timestamp":"2026-01-02T03:04:05.000Z","#, ""),
        boundary(meta, time).replace("compact_boundary", "turn_duration"),
        boundary(meta, time).replace(r#""subtype":"compact_boundary","#, ""),
        boundary(meta, time).replace(r#""type":"system""#, r#""type":"user""#),
        r#"{"type":"user","message":{"content":"compact_boundary compactMetadata"}}"#.to_owned(),
        r#"{"type":"system","subtype":"compact_boundary""#.to_owned(),
    ];
    for line in unmarked {
        assert_eq!(compaction(&line), None, "{line}");
    }
    assert!(compaction(&boundary(meta, time)).is_some());
}
