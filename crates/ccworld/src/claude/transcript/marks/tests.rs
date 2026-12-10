//! Tests for prompt origins and helper meta files, on lines and files written by hand.

use std::fs;

use super::*;
use crate::testutil::TempDir;

fn user(origin: &str) -> String {
    format!(
        r#"{{"type":"user","isSidechain":false,"timestamp":"2026-01-02T03:04:05.000Z","origin":{origin},"message":{{"role":"user","content":"hello"}}}}"#
    )
}

fn starter(line: &str) -> Option<Starter> {
    prompt(line).map(|p| p.starter)
}

#[test]
fn each_origin_kind_names_its_starter() {
    assert_eq!(starter(&user(r#"{"kind":"human"}"#)), Some(Starter::User));
    assert_eq!(starter(&user(r#"{"kind":"peer"}"#)), Some(Starter::Session));
    assert_eq!(
        starter(&user(r#"{"kind":"peer","handback":{"id":"x"}}"#)),
        Some(Starter::Task)
    );
    assert_eq!(
        starter(&user(r#"{"kind":"task-notification"}"#)),
        Some(Starter::Task)
    );
    assert_eq!(
        starter(&user(r#"{"kind":"channel"}"#)),
        Some(Starter::Other)
    );
    assert_eq!(
        starter(&user(r#"{"kind":"coordinator"}"#)),
        Some(Starter::Other)
    );
    assert_eq!(
        starter(&user(r#"{"kind":"new-kind"}"#)),
        Some(Starter::Other)
    );
}

#[test]
fn a_line_without_an_origin_kind_is_no_prompt() {
    let result = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t","content":"x"}]}}"#;
    assert_eq!(prompt(result), None);
    assert_eq!(starter(&user(r#"{"name":"human"}"#)), None);
    assert_eq!(starter(&user(r#"{"kind":7}"#)), None);
    assert_eq!(
        prompt(r#"{"type":"assistant","origin":{"kind":"human"}}"#),
        None
    );
    assert_eq!(prompt(r#"{"type":"user","origin":{"kind":"human""#), None);
}

#[test]
fn a_queued_command_carries_its_origin_on_the_line_or_the_attachment() {
    let top = r#"{"type":"attachment","origin":{"kind":"peer"},"attachment":{"type":"queued_command","prompt":"x"}}"#;
    let inner =
        r#"{"type":"attachment","attachment":{"type":"queued_command","origin":{"kind":"human"}}}"#;
    let other = r#"{"type":"attachment","origin":{"kind":"human"},"attachment":{"type":"file"}}"#;
    assert_eq!(starter(top), Some(Starter::Session));
    assert_eq!(starter(inner), Some(Starter::User));
    assert_eq!(starter(other), None);
}

#[test]
fn a_sidechain_prompt_says_so() {
    let side =
        user(r#"{"kind":"human"}"#).replace(r#""isSidechain":false"#, r#""isSidechain":true"#);
    assert!(prompt(&side).is_some_and(|p| p.sidechain));
    assert!(prompt(&user(r#"{"kind":"human"}"#)).is_some_and(|p| !p.sidechain));
}

#[test]
fn starters_are_named_and_numbered_in_order() {
    let names: Vec<&str> = Starter::ALL.iter().map(|s| s.name()).collect();
    assert_eq!(names, ["user", "session", "task", "other"]);
    for (i, s) in Starter::ALL.iter().enumerate() {
        assert_eq!(s.index(), i);
        assert_eq!(Starter::at(i), Some(*s));
    }
    assert_eq!(Starter::at(4), None);
}

#[test]
fn a_helper_meta_file_gives_its_kind_and_model_and_never_its_description() {
    let dir = TempDir::new("marks-meta");
    let transcript = dir.path().join("agent-a1.jsonl");
    fs::write(
        dir.path().join("agent-a1.meta.json"),
        r#"{"agentType":"Explore","model":"claude-x-1","description":"look at things"}"#,
    )
    .unwrap();
    assert_eq!(
        helper_meta(&transcript),
        HelperMeta {
            label: Some("Explore".to_owned()),
            model: Some("claude-x-1".to_owned()),
        }
    );
}

#[test]
fn a_missing_damaged_or_unsafe_meta_file_gives_nothing() {
    let dir = TempDir::new("marks-meta-bad");
    assert_eq!(
        helper_meta(&dir.path().join("agent-none.jsonl")),
        HelperMeta::default()
    );
    fs::write(dir.path().join("agent-b.meta.json"), "{not json").unwrap();
    assert_eq!(
        helper_meta(&dir.path().join("agent-b.jsonl")),
        HelperMeta::default()
    );
    fs::write(
        dir.path().join("agent-c.meta.json"),
        r#"{"agentType":"has space","model":"ok-model"}"#,
    )
    .unwrap();
    assert_eq!(
        helper_meta(&dir.path().join("agent-c.jsonl")),
        HelperMeta {
            label: None,
            model: Some("ok-model".to_owned()),
        }
    );
}

#[test]
fn kept_names_are_short_and_plain() {
    assert!(is_kept_name("general-purpose"));
    assert!(is_kept_name("a.b_c".replace('_', ":").as_str()));
    assert!(!is_kept_name(""));
    assert!(!is_kept_name(&"a".repeat(65)));
    assert!(is_kept_name(&"a".repeat(64)));
    assert!(is_kept_name("mcp__x__y"));
    assert!(!is_kept_name("a b"));
    assert!(!is_kept_name("caf\u{e9}"));
}
