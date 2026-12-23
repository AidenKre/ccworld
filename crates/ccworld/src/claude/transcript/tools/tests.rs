//! Tests for the tool calls and results of transcript lines written by hand.

use super::*;
use crate::tokens::id_hash;

const TS: &str = r#""timestamp":"2026-01-02T03:04:05.000Z""#;
/// 2026-01-02T03:04:05Z.
const T: u64 = 1_767_323_045_000;

fn assistant(content: &str) -> String {
    format!(r#"{{"type":"assistant",{TS},"message":{{"id":"m1","content":[{content}]}}}}"#)
}

fn user(content: &str) -> String {
    format!(r#"{{"type":"user",{TS},"message":{{"role":"user","content":[{content}]}}}}"#)
}

#[test]
fn a_line_gives_each_call_with_its_name_and_a_read_its_file_hash() {
    let line = assistant(concat!(
        r#"{"type":"text","text":"tool_use"},"#,
        r#"{"type":"tool_use","id":"t1","name":"Read","input":{"file_path":"/w/a.rs"}},"#,
        r#"{"type":"tool_use","id":"t2","name":"Bash","input":{"command":"ls"}},"#,
        r#"{"type":"tool_use","id":"t3","name":"has space","input":{}},"#,
        r#"{"type":"tool_use","name":"Bash"},"#,
        r#"{"type":"tool_use","id":"t4","name":"Read","input":{}}"#
    ));
    assert_eq!(
        calls(&line),
        vec![
            ToolCall {
                id: "t1".to_owned(),
                name: "Read".to_owned(),
                file: Some(id_hash("/w/a.rs")),
                ts_ms: T,
            },
            ToolCall {
                id: "t2".to_owned(),
                name: "Bash".to_owned(),
                file: None,
                ts_ms: T,
            },
            ToolCall {
                id: "t3".to_owned(),
                name: "unknown".to_owned(),
                file: None,
                ts_ms: T,
            },
            ToolCall {
                id: "t4".to_owned(),
                name: "Read".to_owned(),
                file: None,
                ts_ms: T,
            },
        ]
    );
}

#[test]
fn a_call_with_no_name_is_unknown_and_other_lines_give_none() {
    let nameless = assistant(r#"{"type":"tool_use","id":"t1","input":{}}"#);
    assert_eq!(calls(&nameless)[0].name, "unknown");
    let no_time =
        assistant(r#"{"type":"tool_use","id":"t1","name":"Read"}"#).replace(TS, r#""x":1"#);
    assert_eq!(calls(&no_time), vec![]);
    assert_eq!(
        calls(&user(r#"{"type":"tool_use","id":"t1","name":"Read"}"#)),
        vec![]
    );
    assert_eq!(calls(&assistant(r#"{"type":"text","text":"hi"}"#)), vec![]);
    assert_eq!(calls(r#"{"type":"assistant","tool_use"#), vec![]);
}

#[test]
fn a_result_is_measured_as_text_or_as_compact_json() {
    let line = user(concat!(
        r#"{"type":"tool_result","tool_use_id":"t1","content":"abcd"},"#,
        r#"{"type":"tool_result","tool_use_id":"t2","content":[{"type":"text","text":"ab"}]},"#,
        r#"{"type":"tool_result","tool_use_id":"t3"},"#,
        r#"{"type":"tool_result","content":"orphan"},"#,
        r#"{"type":"text","text":"tool_result"}"#
    ));
    let found = results(&line);
    let sizes: Vec<(&str, u64)> = found.iter().map(|r| (r.id.as_str(), r.bytes)).collect();
    assert_eq!(
        sizes,
        [
            ("t1", 4),
            ("t2", r#"[{"type":"text","text":"ab"}]"#.len() as u64),
            ("t3", 0)
        ]
    );
    assert!(found.iter().all(|r| r.ts_ms == T));
    assert_eq!(
        results(&assistant(r#"{"type":"tool_result","tool_use_id":"t1"}"#)),
        vec![]
    );
}

/// What [`items`] was: the matching items copied out of the parsed line.
fn items_by_copying(line: &str, line_kind: &str, kind: &str) -> Option<(Vec<Value>, u64)> {
    if line_type(line) != Some(line_kind) || !line.contains(kind) {
        return None;
    }
    let v = parse(line).ok()?;
    let ts_ms = parse_iso_ms(v.get("timestamp")?.as_str()?)?;
    let content = v.get_path(&["message", "content"])?.as_array()?;
    let found = content
        .iter()
        .filter(|item| item.get("type").and_then(Value::as_str) == Some(kind))
        .cloned()
        .collect();
    Some((found, ts_ms))
}

/// [`calls`] over [`items_by_copying`].
fn calls_by_copying(line: &str) -> Vec<ToolCall> {
    let Some((found, ts_ms)) = items_by_copying(line, "assistant", "tool_use") else {
        return Vec::new();
    };
    found
        .iter()
        .filter_map(|item| {
            let id = item.get("id")?.as_str()?.to_owned();
            let name = item.get("name").and_then(Value::as_str).unwrap_or("");
            let file = (name == READ_TOOL)
                .then(|| item.get_path(&["input", "file_path"])?.as_str())
                .flatten()
                .map(id_hash);
            Some(ToolCall {
                id,
                name: if is_kept_name(name) { name } else { UNKNOWN }.to_owned(),
                file,
                ts_ms,
            })
        })
        .collect()
}

/// [`results`] over [`items_by_copying`].
fn results_by_copying(line: &str) -> Vec<ToolResult> {
    let Some((found, ts_ms)) = items_by_copying(line, "user", "tool_result") else {
        return Vec::new();
    };
    found
        .iter()
        .filter_map(|item| {
            let id = item.get("tool_use_id")?.as_str()?.to_owned();
            let bytes = match item.get("content") {
                None => 0,
                Some(Value::String(text)) => text.len(),
                Some(other) => other.to_compact().len(),
            };
            Some(ToolResult {
                id,
                bytes: u64::try_from(bytes).unwrap_or(u64::MAX),
                ts_ms,
            })
        })
        .collect()
}

/// Items of a content array: calls and results of every shape, and others that only name them.
const ITEMS: [&str; 16] = [
    r#"{"type":"tool_use","id":"t1","name":"Read","input":{"file_path":"/w/a.rs"}}"#,
    r#"{"type":"tool_use","id":"t2","name":"Bash","input":{"command":"ls"}}"#,
    r#"{"type":"tool_use","id":"t3","name":"has space","input":{}}"#,
    r#"{"type":"tool_use","name":"Bash"}"#,
    r#"{"type":"tool_use","id":4,"name":"Bash"}"#,
    r#"{"type":"tool_result","tool_use_id":"t1","content":"abcd"}"#,
    r#"{"type":"tool_result","tool_use_id":"t2","content":[{"type":"text","text":"ab"}]}"#,
    r#"{"type":"tool_result","tool_use_id":"t3"}"#,
    r#"{"type":"tool_result","tool_use_id":"t4","content":{"a":[1,2,{"b":null}]}}"#,
    r#"{"type":"tool_result","tool_use_id":"t5","content":"é\n\"q\" \u00e9"}"#,
    r#"{"type":"tool_result","content":"orphan"}"#,
    r#"{"type":"tool_result","tool_use_id":7,"content":"x"}"#,
    r#"{"type":"text","text":"tool_use tool_result"}"#,
    r#"{"type":"tool_use"}"#,
    r#"{"text":"tool_result"}"#,
    "7",
];

#[test]
fn looking_at_the_items_where_they_are_gives_what_copying_them_out_gave() {
    let (mut seed, mut got) = (0x9E37_79B9_7F4A_7C15_u64, 0);
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % u64::try_from(n).unwrap()).unwrap()
    };
    let kinds = ["assistant", "user", "assistant", "user", "system"];
    let stamps = [
        TS,
        TS,
        r#""timestamp":"nope""#,
        r#""x":1"#,
        r#""timestamp":5"#,
    ];
    for _ in 0..20_000 {
        let items: Vec<&str> = (0..next(5))
            .map(|_| ITEMS.get(next(ITEMS.len())).copied().unwrap())
            .collect();
        let kind = kinds.get(next(kinds.len())).copied().unwrap();
        let stamp = stamps.get(next(stamps.len())).copied().unwrap();
        let content = match next(8) {
            0 => r#""tool_use tool_result""#.to_owned(),
            1 => "null".to_owned(),
            _ => format!("[{}]", items.join(",")),
        };
        let mut line = format!(r#"{{"type":"{kind}",{stamp},"message":{{"content":{content}}}}}"#);
        if next(12) == 0 {
            line.truncate(line.len() - 1 - next(9));
        }
        assert_eq!(calls(&line), calls_by_copying(&line), "{line}");
        assert_eq!(results(&line), results_by_copying(&line), "{line}");
        got += calls(&line).len() + results(&line).len();
    }
    assert!(got > 1_000, "{got}");
}
