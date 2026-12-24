//! Tests for the hook: hand-written payloads in the key order Claude Code sends, the tool
//! summaries, the header scan, oversized input and pruning.

use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use ccworld_json::parse;

use super::*;
use crate::claude::hook_input::{event_from_hook_json, scan_agent_id, scan_header, summarize_tool};
use crate::events::{EventLine, decode};
use crate::testutil::TempDir;

/// The keys a main-agent tool or prompt event starts with, as observed.
macro_rules! main_head {
    () => {
        concat!(
            r#""session_id":"s1","transcript_path":"/srv/a/s1.jsonl","cwd":"/srv/a","#,
            r#""scratchpad_dir":"/srv/a/tmp","prompt_id":"p1","permission_mode":"auto","#,
        )
    };
}

/// The keys a subagent's tool event starts with, as observed.
macro_rules! sub_head {
    () => {
        concat!(
            r#""session_id":"s1","transcript_path":"/srv/a/s1.jsonl","cwd":"/srv/a","#,
            r#""scratchpad_dir":"/srv/a/tmp","prompt_id":"p1","permission_mode":"auto","#,
            r#""agent_id":"ag1","agent_type":"general-purpose","effort":{"level":"high"},"#,
        )
    };
}

const NOW: u64 = 1_800_000_000_000;

fn base(event: &str) -> EventLine {
    EventLine {
        ts_ms: NOW,
        event: event.into(),
        session_id: "s1".to_string(),
        transcript_path: Some("/srv/a/s1.jsonl".to_string()),
        ..EventLine::default()
    }
}

fn read(text: &str) -> EventLine {
    event_from_hook_json(text, NOW).unwrap()
}

#[test]
fn session_start_keeps_its_source() {
    // shape from docs, not yet observed
    let text = concat!(
        r#"{"session_id":"s1","transcript_path":"/srv/a/s1.jsonl","cwd":"/srv/a","#,
        r#""hook_event_name":"SessionStart","source":"startup","model":"claude-x"}"#
    );
    let want = EventLine {
        source: Some("startup".to_string()),
        ..base("SessionStart")
    };
    assert_eq!(read(text), want);
}

#[test]
fn session_end_keeps_its_reason_as_source() {
    // shape from docs, not yet observed
    let text = concat!(
        r#"{"session_id":"s1","transcript_path":"/srv/a/s1.jsonl","cwd":"/srv/a","#,
        r#""permission_mode":"default","hook_event_name":"SessionEnd","reason":"prompt_input_exit"}"#
    );
    let want = EventLine {
        source: Some("prompt_input_exit".to_string()),
        ..base("SessionEnd")
    };
    assert_eq!(read(text), want);
}

#[test]
fn user_prompt_submit_drops_the_prompt() {
    let text = concat!(
        "{",
        main_head!(),
        r#""hook_event_name":"UserPromptSubmit","prompt":"secret plans"}"#
    );
    assert_eq!(read(text), base("UserPromptSubmit"));
}

#[test]
fn permission_request_keeps_tool_and_summary_without_a_tool_use_id() {
    // shape from docs, not yet observed
    let text = concat!(
        r#"{"session_id":"s1","transcript_path":"/srv/a/s1.jsonl","cwd":"/srv/a","#,
        r#""permission_mode":"default","hook_event_name":"PermissionRequest","tool_name":"Bash","#,
        r#""tool_input":{"command":"rm -rf build\necho done","description":"Clean"},"#,
        r#""permission_suggestions":[{"type":"addRules","behavior":"allow"}]}"#
    );
    let want = EventLine {
        tool: Some("Bash".to_string()),
        detail: Some("rm -rf build".to_string()),
        ..base("PermissionRequest")
    };
    assert_eq!(read(text), want);
}

#[test]
fn pre_tool_use_ask_user_question_keeps_the_first_question() {
    let text = concat!(
        "{",
        main_head!(),
        r#""effort":{"level":"high"},"hook_event_name":"PreToolUse","#,
        // tool_input: shape from docs, not yet observed
        r#""tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"Which db?","#,
        r#""header":"DB","options":[{"label":"pg","description":"Postgres"}],"#,
        r#""multiSelect":false},{"question":"Second?"}]},"tool_use_id":"toolu_1"}"#
    );
    let want = EventLine {
        tool: Some("AskUserQuestion".to_string()),
        tool_use_id: Some("toolu_1".to_string()),
        detail: Some("Which db?".to_string()),
        ..base("PreToolUse")
    };
    assert_eq!(read(text), want);
}

#[test]
fn pre_tool_use_exit_plan_mode_drops_the_plan() {
    let text = concat!(
        "{",
        main_head!(),
        r#""effort":{"level":"high"},"hook_event_name":"PreToolUse","#,
        // tool_input: shape from docs, not yet observed
        r##""tool_name":"ExitPlanMode","tool_input":{"plan":"# Plan\nStep one"},"##,
        r#""tool_use_id":"toolu_2"}"#
    );
    let want = EventLine {
        tool: Some("ExitPlanMode".to_string()),
        tool_use_id: Some("toolu_2".to_string()),
        ..base("PreToolUse")
    };
    assert_eq!(read(text), want);
}

#[test]
fn pre_tool_use_from_a_subagent_keeps_the_agent_id() {
    let text = concat!(
        "{",
        sub_head!(),
        r#""hook_event_name":"PreToolUse","tool_name":"Read","#,
        r#""tool_input":{"file_path":"/srv/a/src/main.rs","offset":10,"limit":5},"#,
        r#""tool_use_id":"toolu_3"}"#
    );
    let want = EventLine {
        agent_id: Some("ag1".to_string()),
        tool: Some("Read".to_string()),
        tool_use_id: Some("toolu_3".to_string()),
        detail: Some("main.rs".to_string()),
        ..base("PreToolUse")
    };
    assert_eq!(read(text), want);
}

#[test]
fn notification_keeps_its_type_verbatim_in_note_and_its_message_as_detail() {
    // shape from docs, not yet observed
    for kind in ["permission_prompt", "idle_prompt"] {
        let text = format!(
            "{}{}{}{kind}\"}}",
            r#"{"session_id":"s1","transcript_path":"/srv/a/s1.jsonl","cwd":"/srv/a","#,
            r#""hook_event_name":"Notification","message":"Claude needs you","#,
            r#""title":"Claude Code","notification_type":""#,
        );
        let want = EventLine {
            detail: Some("Claude needs you".to_string()),
            note: Some(kind.to_string()),
            ..base("Notification")
        };
        assert_eq!(read(&text), want);
    }
}

#[test]
fn only_a_background_task_of_a_known_other_type_is_a_job() {
    let kinds = [
        "subagent",
        "teammate",
        "workflow",
        "cloud session",
        "shell",
        "monitor",
        "dream",
    ];
    let mut tasks: Vec<String> = kinds.map(|k| format!(r#"{{"type":"{k}"}}"#)).to_vec();
    tasks.push(r#"{"id":"no type"}"#.to_string());
    let text = format!(
        r#"{{"session_id":"s1","hook_event_name":"Stop","background_tasks":[{}]}}"#,
        tasks.join(",")
    );
    let line = read(&text);
    assert_eq!((line.background_tasks, line.background_jobs), (8, 3));
}

#[test]
fn stop_counts_two_background_tasks_and_drops_the_last_message() {
    let text = concat!(
        "{",
        main_head!(),
        r#""effort":{"level":"high"},"hook_event_name":"Stop","stop_hook_active":false,"#,
        r#""last_assistant_message":"All done.","background_tasks":["#,
        r#"{"id":"b1","type":"shell","status":"running","description":"Serve","command":"make run"},"#,
        r#"{"id":"b2","type":"shell","status":"running","description":"Watch","command":"make w"}"#,
        r#"],"session_crons":[]}"#
    );
    let want = EventLine {
        background_tasks: 2,
        background_jobs: 2,
        ..base("Stop")
    };
    assert_eq!(read(text), want);
}

#[test]
fn stop_failure_keeps_error_and_details() {
    // shape from docs, not yet observed
    let text = concat!(
        r#"{"session_id":"s1","transcript_path":"/srv/a/s1.jsonl","cwd":"/srv/a","#,
        r#""hook_event_name":"StopFailure","error":"rate_limit","#,
        r#""error_details":"429 Too Many Requests","last_assistant_message":"Working"}"#
    );
    let want = EventLine {
        error: Some("rate_limit".to_string()),
        detail: Some("429 Too Many Requests".to_string()),
        ..base("StopFailure")
    };
    assert_eq!(read(text), want);
}

#[test]
fn subagent_start_keeps_the_agent_id() {
    let text = concat!(
        r#"{"session_id":"s1","transcript_path":"/srv/a/s1.jsonl","cwd":"/srv/a","#,
        r#""scratchpad_dir":"/srv/a/tmp","prompt_id":"p1","agent_id":"ag1","#,
        r#""agent_type":"general-purpose","hook_event_name":"SubagentStart"}"#
    );
    let want = EventLine {
        agent_id: Some("ag1".to_string()),
        ..base("SubagentStart")
    };
    assert_eq!(read(text), want);
}

#[test]
fn subagent_stop_keeps_the_agent_and_its_background_tasks() {
    let text = concat!(
        "{",
        sub_head!(),
        r#""hook_event_name":"SubagentStop","stop_hook_active":false,"#,
        r#""agent_transcript_path":"/srv/a/s1/ag1.jsonl","background_tasks":["#,
        r#"{"id":"b1","type":"shell","status":"running","description":"Tail","command":"tail -f x"}"#,
        r#"],"session_crons":[]}"#
    );
    let want = EventLine {
        agent_id: Some("ag1".to_string()),
        background_tasks: 1,
        background_jobs: 1,
        ..base("SubagentStop")
    };
    assert_eq!(read(text), want);
}

#[test]
fn pre_compact_keeps_its_trigger_as_source() {
    // shape from docs, not yet observed
    let text = concat!(
        r#"{"session_id":"s1","transcript_path":"/srv/a/s1.jsonl","cwd":"/srv/a","#,
        r#""hook_event_name":"PreCompact","trigger":"manual","custom_instructions":"keep it"}"#
    );
    let want = EventLine {
        source: Some("manual".to_string()),
        ..base("PreCompact")
    };
    assert_eq!(read(text), want);
}

#[test]
fn post_compact_drops_the_summary() {
    // shape from docs, not yet observed
    let text = concat!(
        r#"{"session_id":"s1","transcript_path":"/srv/a/s1.jsonl","cwd":"/srv/a","#,
        r#""hook_event_name":"PostCompact","trigger":"auto","compact_summary":"long story"}"#
    );
    let want = EventLine {
        source: Some("auto".to_string()),
        ..base("PostCompact")
    };
    assert_eq!(read(text), want);
}

#[test]
fn post_tool_use_keeps_the_tool_use_id_and_drops_the_response() {
    let text = concat!(
        "{",
        sub_head!(),
        r#""hook_event_name":"PostToolUse","tool_name":"Edit","tool_input":{"#,
        r#""file_path":"/srv/a/lib.rs","old_string":"a","new_string":"b","replace_all":false},"#,
        r#""tool_response":{"filePath":"/srv/a/lib.rs","oldString":"a","newString":"b","#,
        r#""originalFile":"a","structuredPatch":[{}],"userModified":false,"replaceAll":false,"#,
        r#""contentNotInModelContext":false},"tool_use_id":"toolu_4","duration_ms":12}"#
    );
    let want = EventLine {
        agent_id: Some("ag1".to_string()),
        tool: Some("Edit".to_string()),
        tool_use_id: Some("toolu_4".to_string()),
        detail: Some("lib.rs".to_string()),
        file: Some(crate::paths::fnv1a(b"/srv/a/lib.rs")),
        ..base("PostToolUse")
    };
    assert_eq!(read(text), want);
}

#[test]
fn post_tool_use_of_a_main_agent_launch_keeps_the_description() {
    let text = concat!(
        "{",
        main_head!(),
        r#""effort":{"level":"high"},"hook_event_name":"PostToolUse","tool_name":"Agent","#,
        r#""tool_input":{"description":"Review it","prompt":"long","subagent_type":"x","#,
        r#""model":"m","isolation":"worktree"},"tool_response":{"isAsync":true,"#,
        r#""status":"async_launched","agentId":"ag2","description":"Review it","#,
        r#""resolvedModel":"m","prompt":"long","outputFile":"/srv/a/o","#,
        r#""canReadOutputFile":true,"canContinueAgent":true},"tool_use_id":"toolu_5","#,
        r#""duration_ms":3}"#
    );
    let want = EventLine {
        tool: Some("Agent".to_string()),
        tool_use_id: Some("toolu_5".to_string()),
        detail: Some("Review it".to_string()),
        ..base("PostToolUse")
    };
    assert_eq!(read(text), want);
}

#[test]
fn post_tool_use_failure_keeps_the_error() {
    let text = concat!(
        "{",
        sub_head!(),
        r#""hook_event_name":"PostToolUseFailure","tool_name":"Bash","#,
        r#""tool_input":{"command":"cargo test","description":"Test"},"tool_use_id":"toolu_6","#,
        r#""error":"Exit code 101","is_interrupt":false,"duration_ms":900}"#
    );
    let want = EventLine {
        agent_id: Some("ag1".to_string()),
        tool: Some("Bash".to_string()),
        tool_use_id: Some("toolu_6".to_string()),
        detail: Some("cargo test".to_string()),
        error: Some("Exit code 101".to_string()),
        ..base("PostToolUseFailure")
    };
    assert_eq!(read(text), want);
}

#[test]
fn every_kept_string_is_cleaned() {
    let text = concat!(
        r#"{"session_id":"s1","transcript_path":"/srv/\u001b[2Ja","hook_event_name":"Stop\u0007","#,
        r#""tool_name":"T\u0000","notification_type":"n\u001b","error":"e\u0007","#,
        r#""source":"s\u0007","message":"m\u001b]0;x\u0007","agent_id":"a\u0007","#,
        r#""tool_use_id":"u\u0007"}"#
    );
    let got = read(text);
    let want = EventLine {
        agent_id: Some("a".to_string()),
        tool: Some("T".to_string()),
        tool_use_id: Some("u".to_string()),
        detail: Some("m]0;x".to_string()),
        note: Some("n".to_string()),
        error: Some("e".to_string()),
        source: Some("s".to_string()),
        transcript_path: None,
        ..base("Stop")
    };
    assert_eq!(got, want);
}

#[test]
fn a_transcript_path_with_a_control_character_is_dropped_not_altered() {
    let text = concat!(
        r#"{"session_id":"s1","transcript_path":"/p/a\u0001b.jsonl","#,
        r#""hook_event_name":"Stop"}"#
    );
    assert_eq!(read(text).transcript_path, None);
}

#[test]
fn a_1500_char_transcript_path_reaches_the_event_line_intact() {
    let path = format!("/p/{}.jsonl", "d".repeat(1500 - 9));
    assert_eq!(path.chars().count(), 1500);
    let text =
        format!(r#"{{"session_id":"s1","transcript_path":"{path}","hook_event_name":"Stop"}}"#);
    let event = read(&text);
    assert_eq!(event.transcript_path.as_deref(), Some(path.as_str()));
    let back = decode(&crate::events::encode(&event)).unwrap();
    assert_eq!(back.transcript_path, Some(path));
}

#[test]
fn a_transcript_path_of_4096_chars_is_kept_and_one_of_4097_is_dropped_not_cut() {
    let with = |n: usize| {
        let path = "p".repeat(n);
        let text =
            format!(r#"{{"session_id":"s1","transcript_path":"{path}","hook_event_name":"Stop"}}"#);
        read(&text).transcript_path
    };
    assert_eq!(with(4096), Some("p".repeat(4096)));
    assert_eq!(with(4097), None);
}

#[test]
fn the_transcript_path_keeps_emoji_and_combining_marks() {
    // A path names a file; text cleaning would turn it into one that does not exist.
    let text = concat!(
        r#"{"session_id":"s1","transcript_path":"/p/é🙂/é/x.jsonl","#,
        r#""hook_event_name":"Stop"}"#
    );
    let got = read(text);
    assert_eq!(
        got.transcript_path.as_deref(),
        Some("/p/e\u{301}\u{1F642}/\u{e9}/x.jsonl")
    );
}

#[test]
fn a_question_with_an_osc_52_escape_is_stored_without_esc_or_bel() {
    let text = concat!(
        r#"{"session_id":"s1","hook_event_name":"PreToolUse","tool_name":"AskUserQuestion","#,
        r#""tool_input":{"questions":[{"question":"Ok?\u001b]52;c;aGk=\u0007 go"}]}}"#
    );
    let detail = read(text).detail.unwrap();
    assert_eq!(detail, "Ok?]52;c;aGk= go");
}

#[test]
fn payloads_without_an_event_or_a_valid_session_are_refused() {
    for text in [
        "not json",
        "[1]",
        r#"{"session_id":"s1"}"#,
        r#"{"session_id":"s1","hook_event_name":""}"#,
        r#"{"session_id":"s1","hook_event_name":"\u0007"}"#,
        r#"{"session_id":"s1","hook_event_name":7}"#,
        r#"{"hook_event_name":"Stop"}"#,
        r#"{"session_id":"../x","hook_event_name":"Stop"}"#,
        r#"{"session_id":"","hook_event_name":"Stop"}"#,
        r#"{"session_id":5,"hook_event_name":"Stop"}"#,
    ] {
        assert_eq!(event_from_hook_json(text, NOW), None, "{text}");
    }
}

#[test]
fn a_non_array_background_tasks_counts_as_none() {
    let text = r#"{"session_id":"s1","hook_event_name":"Stop","background_tasks":{"a":1}}"#;
    assert_eq!(read(text).background_tasks, 0);
}

mod peer;
mod run;
mod summaries;

#[test]
fn is_json_tells_a_parser_refusal_from_a_valid_document() {
    assert!(is_json(r#"{"session_id":"../x"}"#));
    assert!(!is_json("{"));
    let deep = format!("{}0{}", "[".repeat(200), "]".repeat(200));
    assert!(!is_json(&deep));
}
