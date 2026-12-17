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

/// What [`prompt`] was before it skipped lines that cannot name an origin.
fn prompt_by_parsing(line: &str) -> Option<Prompt> {
    let kind = line_type(line)?;
    if kind != "user" && kind != "attachment" {
        return None;
    }
    let v = parse(line).ok()?;
    let origin = if kind == "user" {
        v.get("origin")?
    } else {
        let attachment = v.get("attachment")?;
        if attachment.get("type")?.as_str()? != "queued_command" {
            return None;
        }
        v.get("origin").or_else(|| attachment.get("origin"))?
    };
    let starter = match origin.get("kind")?.as_str()? {
        "human" => Starter::User,
        "peer" if origin.get("handback").is_some() => Starter::Task,
        "peer" => Starter::Session,
        "task-notification" => Starter::Task,
        _ => Starter::Other,
    };
    Some(Prompt {
        starter,
        sidechain: is_true(v.get("isSidechain")),
    })
}

/// Members of a line's object: some with an origin, some spelling it by escapes, some that only
/// look like one.
const MEMBERS: [&str; 19] = [
    r#""origin":{"kind":"human"}"#,
    r#""origin":{"kind":"peer","handback":{"id":"x"}}"#,
    r#""origin":{"kind":"task-notification"}"#,
    r#""\u006frigin":{"kind":"human"}"#,
    r#""orig\u0069n":{"kind":"peer"}"#,
    r#""origin":{"k\u0069nd":"channel"}"#,
    r#""origin":{"kind":7}"#,
    r#""note":"the origin of it""#,
    r#""note":"a \u00e9 and \\u006frigin""#,
    r#""message":{"origin":{"kind":"human"},"content":"hi"}"#,
    r#""attachment":{"type":"queued_command","origin":{"kind":"human"}}"#,
    r#""attachment":{"type":"queued_command","prompt":"x"}"#,
    r#""attachment":{"type":"file","origin":{"kind":"human"}}"#,
    r#""isSidechain":true"#,
    r#""isSidechain":false"#,
    r#""content":[{"type":"tool_result","tool_use_id":"t","content":"line\nbreak \"q\""}]"#,
    r#""big":"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx""#,
    r#""n":1"#,
    r#""o":{"origi":"n","rigin":1}"#,
];

#[test]
fn a_line_that_cannot_name_an_origin_is_not_parsed_and_every_other_gives_what_parsing_gave() {
    let (mut seed, mut found, mut none) = (0x2545_F491_4F6C_DD1D_u64, 0, 0);
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % u64::try_from(n).unwrap()).unwrap()
    };
    let types = ["user", "attachment", "assistant", "system", "user", "user"];
    for _ in 0..20_000 {
        let members: Vec<&str> = (0..next(5))
            .map(|_| MEMBERS.get(next(MEMBERS.len())).copied().unwrap())
            .collect();
        let kind = types.get(next(types.len())).copied().unwrap();
        let mut line = format!(r#"{{"type":"{kind}",{}}}"#, members.join(","));
        if next(10) == 0 {
            line.truncate(line.len() - 1 - next(8));
        }
        let want = prompt_by_parsing(&line);
        assert_eq!(prompt(&line), want, "{line}");
        found += usize::from(want.is_some());
        none += usize::from(want.is_none());
    }
    assert!(found > 1_000 && none > 1_000, "{found} found, {none} none");
}

#[test]
fn an_origin_spelled_by_escapes_is_found_and_one_in_a_value_is_not() {
    let escaped = r#"{"type":"user","\u006frigin":{"kind":"human"}}"#;
    assert_eq!(starter(escaped), Some(Starter::User));
    let in_value = r#"{"type":"user","note":"origin","message":{"content":"origin"}}"#;
    assert_eq!(prompt(in_value), None);
}
