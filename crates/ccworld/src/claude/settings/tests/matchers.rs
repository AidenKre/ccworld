//! Tests for `settings`: hooks under the wrong matcher are moved out and do not count as installed.

use super::*;

/// The matcher of every group of `event` that holds a ccworld hook.
fn matchers_of_ours(v: &Value, event: &str) -> Vec<Option<String>> {
    let groups = v.get("hooks").and_then(|h| h.get(event)).unwrap();
    let ours = |g: &&Value| {
        let hs = g.get("hooks").and_then(Value::as_array).unwrap();
        hs.iter().any(|h| is_ours(h, EXE))
    };
    let matcher = |g: &Value| g.get("matcher").and_then(Value::as_str).map(str::to_string);
    let groups = groups.as_array().unwrap();
    groups.iter().filter(ours).map(matcher).collect()
}

const OURS: &str =
    r#"{"type":"command","command":"'/opt/ccworld' hook","async":true,"timeout":10}"#;

#[test]
fn install_moves_a_handler_out_of_a_group_with_the_wrong_matcher() {
    let mine = r#"{"type":"command","command":"mine"}"#;
    let post = format!(r#""PostToolUse":[{{"matcher":"Bash","hooks":[{mine},{OURS}]}}]"#);
    let pre = format!(r#""PreToolUse":[{{"matcher":"AskUserQuestion","hooks":[{OURS}]}}]"#);
    let before = format!(r#"{{"hooks":{{{post},{pre}}}}}"#);
    let (out, log) = inst(&json(&before), EXE, false);
    let (post_note, pre_note) = (
        "move hook PostToolUse: '/opt/ccworld' hook (async, 10 s timeout)",
        "move hook PreToolUse: '/opt/ccworld' hook (async, 10 s timeout)",
    );
    let moves: Vec<_> = log.iter().filter(|l| l.starts_with("move")).collect();
    assert!(moves.contains(&&post_note.to_string()), "{log:?}");
    assert!(moves.contains(&&pre_note.to_string()), "{log:?}");
    assert_eq!(moves.len(), 2, "{log:?}");
    assert_eq!(matchers_of_ours(&out, "PostToolUse"), [None]);
    let pre = matchers_of_ours(&out, "PreToolUse");
    assert_eq!(pre, [Some("AskUserQuestion|ExitPlanMode".to_string())]);
    let post = out.get("hooks").unwrap().get("PostToolUse").unwrap();
    let first = &post.as_array().unwrap()[0];
    assert_eq!(first.get("matcher").unwrap().as_str(), Some("Bash"));
    assert_eq!(first.get("hooks").unwrap().as_array().unwrap().len(), 1);
    let (again, log) = inst(&out, EXE, false);
    assert_eq!(again, out);
    assert_eq!(log, Vec::<String>::new());
}

#[test]
fn a_catch_all_matcher_counts_as_no_matcher() {
    for matcher in [r#""matcher":"","#, r#""matcher":"*","#, ""] {
        let before = format!(r#"{{"hooks":{{"Stop":[{{{matcher}"hooks":[{OURS}]}}]}}}}"#);
        let full = inst(&json(&before), EXE, false).0;
        let (out, log) = inst(&full, EXE, false);
        assert_eq!(out, full, "{matcher}");
        assert_eq!(log, Vec::<String>::new(), "{matcher}");
        let stop = out.get("hooks").unwrap().get("Stop").unwrap();
        assert_eq!(stop.as_array().unwrap().len(), 1, "{matcher}");
    }
}

#[test]
fn a_copy_under_the_wrong_matcher_beside_a_right_one_is_removed_and_logged() {
    let mine = r#"{"type":"command","command":"mine"}"#;
    let wrong = format!(r#"{{"hooks":[{OURS}]}}"#);
    let right = format!(r#"{{"matcher":"Bash","hooks":[{mine},{OURS}]}}"#);
    let before = json(&format!(
        r#"{{"hooks":{{"PostToolUse":[{wrong},{right}]}}}}"#
    ));
    let (full, log) = inst(&before, EXE, false);
    assert_eq!(matchers_of_ours(&full, "PostToolUse").len(), 1);
    let removed = "remove hook PostToolUse: '/opt/ccworld' hook (a copy under another matcher)";
    assert!(log.iter().any(|l| l == removed), "{log:?}");
}

#[test]
fn hooks_under_the_wrong_matcher_do_not_count_as_installed() {
    let mut full = installed("{}", false);
    assert!(hooks_installed(&full, ""));
    let pre = format!(r#"[{{"matcher":"AskUserQuestion","hooks":[{OURS}]}}]"#);
    assert!(full.get_mut("hooks").unwrap().set("PreToolUse", json(&pre)));
    assert!(!hooks_installed(&full, ""));
}
