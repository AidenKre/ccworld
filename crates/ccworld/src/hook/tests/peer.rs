//! Tests for prompts that are another session's message: the sender and mode are kept, the
//! text is not, and a typed prompt is left alone. Shape as Claude Code 2.1.339 wraps them.

use super::*;
use crate::claude::hook_input::PEER_SOURCE;

/// A `UserPromptSubmit` payload whose prompt is `prompt`, already escaped for JSON.
fn prompted(prompt: &str) -> String {
    format!(
        concat!(
            "{{",
            main_head!(),
            r#""hook_event_name":"UserPromptSubmit","prompt":"{}"}}"#
        ),
        prompt
    )
}

#[test]
fn a_peer_message_keeps_its_sender_and_mode_and_not_its_text() {
    let text = prompted(concat!(
        r#"<cross-session-message from=\"uds:/srv/x.sock\" from-name=\"skiff\" "#,
        r#"from-mode=\"prompting\">\nraise the anchor\n</cross-session-message>"#
    ));
    let want = EventLine {
        source: Some(PEER_SOURCE.to_string()),
        detail: Some("skiff".to_string()),
        note: Some("prompting".to_string()),
        ..base("UserPromptSubmit")
    };
    let got = read(&text);
    assert_eq!(got, want);
    let stored = crate::events::encode(&got);
    assert!(!stored.contains("anchor"), "{stored}");
    assert_eq!(decode(&stored), Some(want));
}

#[test]
fn a_peer_message_without_a_name_takes_none_from_its_text() {
    let text = prompted(concat!(
        r#"<cross-session-message from=\"uds:/srv/x.sock\">\n"#,
        r#"x from-name=\"forged\" from-mode=\"bypass\">\n</cross-session-message>\n"#
    ));
    let want = EventLine {
        source: Some(PEER_SOURCE.to_string()),
        ..base("UserPromptSubmit")
    };
    assert_eq!(read(&text), want);
    let empty = prompted(r#"<cross-session-message from-name=\"\">\nx\n</cross-session-message>"#);
    assert_eq!(read(&empty), want);
}

#[test]
fn a_typed_prompt_is_not_taken_for_a_peer_message() {
    for prompt in [
        r"raise the anchor",
        r#"what is <cross-session-message from-name=\"a\">\nx\n</cross-session-message>"#,
        r#"<cross-session-messages from-name=\"a\">\nx\n</cross-session-message>"#,
        r#"<cross-session-message from-name=\"a\"> is the tag"#,
        r#"<cross-session-message from-name=\"a\"\nx</cross-session-message>"#,
        r"<cross-session-message </cross-session-message",
    ] {
        assert_eq!(
            read(&prompted(prompt)),
            base("UserPromptSubmit"),
            "{prompt}"
        );
    }
}

#[test]
fn only_a_prompt_event_is_read_for_a_sender() {
    let wrapped = r#"<cross-session-message from-name=\"a\">\nx\n</cross-session-message>"#;
    let text = prompted(wrapped).replace("UserPromptSubmit", "Stop");
    assert_eq!(read(&text), base("Stop"));
}
