//! Tests for the tool calls and results of transcript lines written by hand.

use super::*;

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
