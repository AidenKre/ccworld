//! Tests for `summarize_tool` and `scan_header`, with tool inputs shaped as observed.

use super::*;

fn summary(tool: &str, input: &str) -> Option<String> {
    summarize_tool(tool, &parse(input).unwrap())
}

#[test]
fn each_tool_gives_its_own_field() {
    let cases = [
        (
            "Bash",
            r#"{"command":"cargo test","timeout":600,"description":"Test"}"#,
            "cargo test",
        ),
        (
            "Edit",
            r#"{"file_path":"/srv/a/src/lib.rs","old_string":"x","new_string":"y"}"#,
            "lib.rs",
        ),
        (
            "Write",
            r#"{"file_path":"/srv/a/notes.txt","content":"long body"}"#,
            "notes.txt",
        ),
        (
            "Read",
            r#"{"file_path":"/srv/a/b/c.toml","offset":1,"limit":2}"#,
            "c.toml",
        ),
        (
            "MultiEdit",
            r#"{"file_path":"/srv/a/m.rs","edits":[]}"#,
            "m.rs",
        ),
        (
            "NotebookEdit",
            r#"{"notebook_path":"/srv/a/n.ipynb","new_source":"x"}"#,
            "n.ipynb",
        ),
        (
            "Glob",
            r#"{"pattern":"**/*.rs","path":"/srv/a"}"#,
            "**/*.rs",
        ),
        (
            "Grep",
            r#"{"pattern":"fn main","path":"/srv/a"}"#,
            "fn main",
        ),
        (
            "WebFetch",
            r#"{"url":"https://example.org/x","prompt":"read"}"#,
            "https://example.org/x",
        ),
        ("WebSearch", r#"{"query":"rust octants"}"#, "rust octants"),
        (
            "Task",
            r#"{"description":"Find it","prompt":"long"}"#,
            "Find it",
        ),
        (
            "Agent",
            r#"{"description":"Review","prompt":"long","subagent_type":"x"}"#,
            "Review",
        ),
        (
            "AskUserQuestion",
            r#"{"questions":[{"question":"Pick?","header":"H"}]}"#,
            "Pick?",
        ),
    ];
    for (tool, input, want) in cases {
        assert_eq!(summary(tool, input), Some(want.to_string()), "{tool}");
    }
}

#[test]
fn a_multi_line_bash_command_gives_its_first_line() {
    let input = r#"{"command":"cd /srv/a && make\ncargo test\nexit 0"}"#;
    assert_eq!(
        summary("Bash", input),
        Some("cd /srv/a && make".to_string())
    );
}

#[test]
fn a_bash_command_starting_with_blank_lines_gives_its_first_non_blank_line() {
    let input = r#"{"command":"\n  \t\ncargo build\ncargo test"}"#;
    assert_eq!(summary("Bash", input), Some("cargo build".to_string()));
}

#[test]
fn file_path_wins_over_notebook_path() {
    let input = r#"{"file_path":"/srv/a/f.rs","notebook_path":"/srv/a/n.ipynb"}"#;
    assert_eq!(summary("Edit", input), Some("f.rs".to_string()));
}

#[test]
fn a_missing_or_unusable_field_gives_none() {
    let cases = [
        ("Bash", r#"{"description":"no command"}"#),
        ("Bash", r#"{"command":""}"#),
        ("Bash", r#"{"command":7}"#),
        ("Bash", r#"{"command":"\n \n"}"#),
        ("Read", r#"{"offset":1}"#),
        ("Read", r#"{"file_path":"/"}"#),
        ("Glob", r"{}"),
        ("WebFetch", r#"{"prompt":"x"}"#),
        ("WebSearch", r"{}"),
        ("Task", r#"{"prompt":"x"}"#),
        ("AskUserQuestion", r#"{"questions":[]}"#),
        ("AskUserQuestion", r#"{"questions":{"question":"x"}}"#),
        (
            "AskUserQuestion",
            r#"{"questions":[{"header":"no question"}]}"#,
        ),
        ("AskUserQuestion", r#"{"questions":[{"question":1}]}"#),
    ];
    for (tool, input) in cases {
        assert_eq!(summary(tool, input), None, "{tool} {input}");
    }
}

#[test]
fn tools_without_a_summary_give_none() {
    let input = r#"{"skill":"x","message":"y","plan":"z","command":"w","description":"d"}"#;
    for tool in ["Skill", "SubagentHandback", "ExitPlanMode", "bash", ""] {
        assert_eq!(summary(tool, input), None, "{tool}");
    }
}

#[test]
fn a_summary_is_cleaned() {
    let input = r#"{"pattern":"a\u001b[31mb\u0007c\tz"}"#;
    assert_eq!(summary("Grep", input), Some("a[31mbc z".to_string()));
}

#[test]
fn the_header_is_found_in_raw_bytes() {
    let head =
        br#"{"session_id":"s-1_A","transcript_path":"/srv/a/t","hook_event_name":"Stop","x":"#;
    assert_eq!(
        scan_header(head),
        Some(("Stop".to_string(), "s-1_A".to_string()))
    );
}

#[test]
fn whitespace_after_the_colon_is_allowed() {
    let head = b"{\"session_id\": \t\"s1\",\n\"hook_event_name\":\r\n \"Stop\"";
    assert_eq!(
        scan_header(head),
        Some(("Stop".to_string(), "s1".to_string()))
    );
}

#[test]
fn a_key_quoted_inside_a_string_is_not_taken() {
    let head =
        br#"{"prompt":"say \"session_id\":\"evil\"","session_id":"good","hook_event_name":"Stop"}"#;
    assert_eq!(
        scan_header(head),
        Some(("Stop".to_string(), "good".to_string()))
    );
}

#[test]
fn a_header_that_is_missing_cut_or_unsafe_gives_none() {
    let cases: [&[u8]; 9] = [
        br#"{"session_id":"s1"}"#,
        br#"{"hook_event_name":"Stop"}"#,
        br#"{"session_id":"s1","hook_event_name":"Sto"#,
        br#"{"session_id":"s1","hook_event_name":7}"#,
        br#"{"session_id":"s1","hook_event_name":"#,
        br#"{"session_id":"../x","hook_event_name":"Stop"}"#,
        br#"{"session_id":"s1","hook_event_name":"St op"}"#,
        br#"{"session_id":"s1","hook_event_name":""}"#,
        b"{\"session_id\":\"s\xff\",\"hook_event_name\":\"Stop\"}",
    ];
    for head in cases {
        assert_eq!(scan_header(head), None, "{}", String::from_utf8_lossy(head));
    }
}

#[test]
fn the_agent_id_before_the_event_name_is_found() {
    let head =
        br#"{"session_id":"s1","agent_id": "ag-1","agent_type":"x","hook_event_name":"Stop""#;
    assert_eq!(scan_agent_id(head), Some("ag-1".to_string()));
}

#[test]
fn an_agent_id_that_is_late_unsafe_or_without_an_event_name_is_not_taken() {
    let cases: [&[u8]; 4] = [
        br#"{"session_id":"s1","hook_event_name":"PreToolUse","tool_input":{"agent_id":"ag1"}"#,
        br#"{"session_id":"s1","agent_id":"../ag","hook_event_name":"Stop""#,
        br#"{"session_id":"s1","agent_id":"ag1","hook_event_nam"#,
        br#"{"session_id":"s1","hook_event_name":"Stop""#,
    ];
    for head in cases {
        assert_eq!(
            scan_agent_id(head),
            None,
            "{}",
            String::from_utf8_lossy(head)
        );
    }
}
