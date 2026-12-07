//! Tests for how `settings` reads shell-quoted wrappers and hook commands the way the CLI does.

use super::tests::{EXE, command_at, inst, installed, json, rem};
use super::*;

#[test]
fn double_quoted_and_unquoted_wrappers_are_read_like_the_cli_reads_them() {
    let cases = [
        r#""/opt/ccworld" statusline -- "my-sl --short""#,
        "/opt/ccworld statusline -- my-sl --short",
    ];
    for cmd in cases {
        let mut before = json(r#"{"statusLine":{"type":"command"}}"#);
        if let Some(line) = before.get_mut("statusLine") {
            line.set("command", cmd.into());
        }
        let once = inst(&before, EXE, true).0;
        assert_eq!(
            command_at(&once),
            Some("'/opt/ccworld' statusline -- 'my-sl --short'"),
            "{cmd}"
        );
        let back = rem(&once).0;
        assert_eq!(command_at(&back), Some("my-sl --short"), "{cmd}");
    }
}

#[test]
fn double_quoted_hook_is_ours_so_install_adds_none_and_remove_takes_it() {
    let text = installed("{}", false).to_pretty();
    let hand = text.replace("'/opt/ccworld' hook", r#"\"/opt/ccworld\" hook"#);
    let before = json(&hand);
    assert!(hooks_installed(&before, ""));
    let (out, log) = inst(&before, EXE, false);
    assert_eq!(log.len(), 14, "each entry is only re-quoted");
    let stop = out.get("hooks").and_then(|h| h.get("Stop"));
    assert_eq!(stop.and_then(Value::as_array).map(<[Value]>::len), Some(1));
    assert!(rem(&before).0.get("hooks").is_none());
}

#[test]
fn backslashes_in_double_quotes_escape_only_four_characters() {
    let cases = [
        (r#""a\"b""#, Some(r#"a"b"#)),
        (r#""a\\b""#, Some(r"a\b")),
        (r#""a\$b""#, Some("a$b")),
        ("\"a\\`b\"", Some("a`b")),
        (r#""a\nb""#, Some(r"a\nb")),
        (r#"'a"b'"#, Some(r#"a"b"#)),
        (r"'a\nb'", Some(r"a\nb")),
        (r#""open"#, None),
    ];
    for (text, want) in cases {
        assert_eq!(shell_unquote(text).as_deref(), want, "{text}");
    }
}

#[test]
fn a_multi_word_wrapper_is_restored_with_its_quoting_flattened() {
    let cmd = r#"/o/ccworld statusline -- printf '%s\n' "a b""#;
    let mut before = json(r#"{"statusLine":{"type":"command"}}"#);
    if let Some(line) = before.get_mut("statusLine") {
        line.set("command", cmd.into());
    }
    let (out, log) = rem(&before);
    assert_eq!(command_at(&out), Some(r"printf %s\n a b"));
    assert_eq!(log, [r"restore status line: printf %s\n a b"]);
}
