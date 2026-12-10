//! Tests for what the keeper's hooks read and print, on hand-written payloads.

use super::*;
use ccworld_json::parse;

fn payload(tool: &str, input: &str, response: &str) -> String {
    format!(
        r#"{{"session_id":"s1","hook_event_name":"PostToolUse","tool_name":"{tool}","tool_input":{input},"tool_response":{response}}}"#
    )
}

fn context_of(output: &str) -> String {
    let root = parse(output).unwrap();
    let inner = root.get("hookSpecificOutput").unwrap();
    assert_eq!(
        inner.get("hookEventName").and_then(Value::as_str),
        Some("UserPromptSubmit")
    );
    let text = inner.get("additionalContext").and_then(Value::as_str);
    text.unwrap().to_string()
}

#[test]
fn only_a_send_message_payload_is_a_send() {
    assert!(is_send(r#"{"tool_name":"SendMessage"}"#));
    assert!(!is_send(r#"{"tool_name":"Bash"}"#));
    assert!(!is_send(r#"{"tool_input":{"tool_name":"SendMessage"}}"#));
    assert!(!is_send(r#"{"tool_name":"SendMessage""#));
    assert!(!is_send(""));
}

#[test]
fn a_send_keeps_its_target_and_id_and_no_text() {
    let text = payload(
        "SendMessage",
        r#"{"to":"skiff","summary":"a label","message":"the body"}"#,
        r#"{"success":true,"message":"delivered","msg_id":"m-1"}"#,
    );
    let want = Send {
        target: "skiff".to_string(),
        reference: None,
        msg_id: Some("m-1".to_string()),
    };
    assert_eq!(sent(&text), Some(want));
}

#[test]
fn a_result_without_an_id_still_gives_the_target() {
    for response in [
        r#"{"success":true}"#,
        r#""delivered""#,
        r#"{"msg_id":7}"#,
        r#"{"msg_id":"not a token"}"#,
    ] {
        let text = payload("SendMessage", r#"{"to":"skiff"}"#, response);
        let want = Send {
            target: "skiff".to_string(),
            reference: None,
            msg_id: None,
        };
        assert_eq!(sent(&text), Some(want), "{response}");
    }
    let bare = r#"{"tool_name":"SendMessage","tool_input":{"to":"skiff"}}"#;
    assert_eq!(sent(bare).unwrap().msg_id, None);
}

#[test]
fn nothing_was_sent_without_a_target_or_when_the_result_says_it_failed() {
    let ok = r#"{"success":true}"#;
    let to = r#"{"to":"skiff"}"#;
    assert_eq!(sent(&payload("Bash", to, ok)), None);
    assert_eq!(sent(&payload("SendMessage", "{}", ok)), None);
    assert_eq!(sent(&payload("SendMessage", r#"{"to":""}"#, ok)), None);
    assert_eq!(sent(&payload("SendMessage", r#"{"to":3}"#, ok)), None);
    let failed = r#"{"success":false,"msg_id":"m-1"}"#;
    assert_eq!(sent(&payload("SendMessage", to, failed)), None);
    assert_eq!(sent("not json"), None);
}

#[test]
fn a_target_is_cleaned_and_bounded() {
    let long = format!(r#"{{"to":"a\u001b{}"}}"#, "b".repeat(400));
    let got = sent(&payload("SendMessage", &long, "{}")).unwrap().target;
    assert_eq!(got.chars().count(), MAX_TARGET);
    assert!(got.starts_with("ab"), "{got}");
}

#[test]
fn context_at_the_ceiling_is_passed_whole() {
    assert_eq!(MAX_CONTEXT_CHARS, 8_999);
    // A full status line leaves room for a full note.
    assert_eq!(MAX_CONTEXT_CHARS, MAX_STATUS_CHARS - 1 + MAX_NOTE_CHARS);
    // Two bytes a character, so a ceiling counted in bytes would cut.
    let text = "é".repeat(MAX_CONTEXT_CHARS);
    assert_eq!(context_of(&prompt_context(&text)), text);
}

#[test]
fn context_over_the_ceiling_is_cut_and_still_json() {
    let text = format!("{}\"\\", "é".repeat(MAX_CONTEXT_CHARS - 1));
    let got = context_of(&prompt_context(&text));
    assert_eq!(got.chars().count(), MAX_CONTEXT_CHARS);
    assert!(text.starts_with(&got));
    assert!(got.ends_with('"'));
}

#[test]
fn context_is_one_line_in_the_shape_claude_code_reads() {
    assert_eq!(
        prompt_context("a\n\"b\""),
        r#"{"hookSpecificOutput":{"hookEventName":"UserPromptSubmit","additionalContext":"a\n\"b\""}}"#
    );
}

#[test]
fn the_usage_note_names_the_file_and_what_it_is_for() {
    let note = usage_note(Path::new("/cfg/keeper/usage.md")).unwrap();
    assert!(note.contains("is the file /cfg/keeper/usage.md."), "{note}");
    assert!(note.contains("token use"), "{note}");
    assert!(note.chars().count() < MAX_NOTE_CHARS);
}

#[test]
fn the_usage_note_is_withheld_for_a_path_it_cannot_state_truly_or_briefly() {
    assert_eq!(usage_note(Path::new("/cfg/a\nb/usage.md")), None);
    let long = format!("/{}/usage.md", "d".repeat(MAX_NOTE_CHARS));
    assert_eq!(usage_note(Path::new(&long)), None);
    // Just under the ceiling is still said.
    let base = usage_note(Path::new("/x")).unwrap().chars().count();
    let fits = format!("/{}", "d".repeat(MAX_NOTE_CHARS - base));
    assert!(usage_note(Path::new(&fits)).is_some());
    let over = format!("/{}", "d".repeat(MAX_NOTE_CHARS - base + 1));
    assert_eq!(usage_note(Path::new(&over)), None);
}

#[test]
fn a_trailing_ref_is_split_from_the_name() {
    assert_eq!(split_ref("skiff [a1-b_2]"), ("skiff", Some("a1-b_2")));
    assert_eq!(split_ref("old skiff [r7]"), ("old skiff", Some("r7")));
    assert_eq!(split_ref("skiff [x] [r7]"), ("skiff [x]", Some("r7")));
}

#[test]
fn a_target_without_a_ref_is_all_name() {
    for to in [
        "skiff",
        "skiff [two words]",
        "skiff []",
        "skiff[r7]",
        "skiff [r7] ",
        "skiff [r7",
        " [r7]",
        "[r7]",
        "skiff [r.7]",
    ] {
        assert_eq!(split_ref(to), (to, None), "{to}");
    }
}

#[test]
fn a_send_to_a_name_and_ref_keeps_them_apart() {
    let text = payload(
        "SendMessage",
        r#"{"to":"skiff [r7]"}"#,
        r#"{"msg_id":"m-1"}"#,
    );
    let want = Send {
        target: "skiff".to_string(),
        reference: Some("r7".to_string()),
        msg_id: Some("m-1".to_string()),
    };
    assert_eq!(sent(&text), Some(want));
}

#[test]
fn a_send_whose_name_cleans_to_nothing_keeps_the_whole_to_as_its_target() {
    let text = payload(
        "SendMessage",
        "{\"to\":\"\u{200b} [r7]\"}",
        r#"{"msg_id":"m-1"}"#,
    );
    let want = Send {
        target: " [r7]".to_string(),
        reference: None,
        msg_id: Some("m-1".to_string()),
    };
    assert_eq!(sent(&text), Some(want));
}

#[test]
fn a_name_followed_by_two_spaces_and_a_ref_loses_its_trailing_space() {
    let text = payload("SendMessage", r#"{"to":"skiff  [r7]"}"#, "{}");
    let want = Send {
        target: "skiff".to_string(),
        reference: Some("r7".to_string()),
        msg_id: None,
    };
    assert_eq!(sent(&text), Some(want));
}

#[test]
fn the_session_id_is_read_only_when_it_is_a_token() {
    let id = |payload: &str| session_id(payload);
    assert_eq!(
        id(r#"{"session_id":"k-1","prompt":"x"}"#).as_deref(),
        Some("k-1")
    );
    assert_eq!(id(r#"{"session_id":"../etc/passwd"}"#), None);
    assert_eq!(id(r#"{"session_id":7}"#), None);
    assert_eq!(id(r#"{"prompt":"x"}"#), None);
    assert_eq!(id("not json"), None);
}
