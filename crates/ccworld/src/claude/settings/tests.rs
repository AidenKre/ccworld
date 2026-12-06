//! Tests for `settings`: pure edits on parsed values, and the capped read in a `TempDir`.

use super::*;
use crate::testutil::TempDir;
use ccworld_json::parse;
use std::os::unix::ffi::OsStrExt;

const EXE: &str = "/opt/ccworld";

fn json(text: &str) -> Value {
    parse(text).unwrap()
}

fn installed(text: &str, wrap: bool) -> Value {
    inst(&json(text), EXE, wrap).0
}

fn inst(v: &Value, exe: &str, wrap: bool) -> (Value, Vec<String>) {
    let e = install(v, exe, wrap);
    (e.value, e.changes)
}

fn rem(v: &Value) -> (Value, Vec<String>) {
    let e = remove(v);
    (e.value, e.changes)
}

fn command_at(v: &Value) -> Option<&str> {
    v.get("statusLine")?.get("command")?.as_str()
}

#[test]
fn install_into_empty_adds_every_event_async_with_timeout() {
    let (out, log) = inst(&json("{}"), EXE, false);
    assert_eq!(log.len(), 14);
    assert_eq!(
        log[5],
        "add hook Stop: '/opt/ccworld' hook (async, 10 s timeout)"
    );
    let hooks = out.get("hooks").unwrap();
    assert_eq!(hooks.as_object().unwrap().len(), 14);
    let stop = hooks.get("Stop").unwrap().as_array().unwrap();
    assert_eq!(
        stop[0].to_compact(),
        r#"{"hooks":[{"type":"command","command":"'/opt/ccworld' hook","async":true,"timeout":10}]}"#
    );
    let pre = hooks.get("PreToolUse").unwrap().as_array().unwrap();
    assert_eq!(
        pre[0].get("matcher").unwrap().as_str(),
        Some("AskUserQuestion|ExitPlanMode")
    );
    assert!(hooks_installed(&out));
}

#[test]
fn users_own_hook_stays_first_and_key_order_is_kept() {
    let before = r#"{"zeta":1,"hooks":{"Stop":[{"hooks":[{"type":"command","command":"mine"}]}]},"alpha":2}"#;
    let out = installed(before, false);
    let keys: Vec<_> = out
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, _)| k.as_str())
        .collect();
    assert_eq!(keys, ["zeta", "hooks", "alpha"]);
    let stop = out.get("hooks").unwrap().get("Stop").unwrap();
    let stop = stop.as_array().unwrap();
    assert_eq!(stop.len(), 2);
    let first = stop[0].get("hooks").unwrap().as_array().unwrap();
    assert_eq!(first[0].get("command").unwrap().as_str(), Some("mine"));
    assert!(
        out.to_pretty()
            .starts_with("{\n  \"zeta\": 1,\n  \"hooks\": {\n    \"Stop\"")
    );
}

#[test]
fn install_twice_changes_nothing_and_a_moved_exe_updates_in_place() {
    let once = installed("{}", true);
    let (twice, log) = inst(&once, EXE, true);
    assert_eq!(twice, once);
    assert_eq!(log, Vec::<String>::new());
    let (moved, log) = inst(&once, "/srv/ccworld", true);
    assert_eq!(log.len(), 15);
    assert_eq!(log[0], "update hook SessionStart: '/srv/ccworld' hook");
    assert!(log.contains(&"update status line: '/opt/ccworld' statusline".to_string()));
    let stop = moved.get("hooks").unwrap().get("Stop").unwrap();
    assert_eq!(stop.as_array().unwrap().len(), 1);
    assert_eq!(command_at(&moved), Some("'/srv/ccworld' statusline"));
}

#[test]
fn remove_undoes_install_exactly() {
    let cases = [
        "{}",
        r#"{"a":1}"#,
        r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"mine"}]}],"Other":[]}}"#,
        r#"{"statusLine":{"type":"command","command":"echo hi | cut -c1-5 'x'","padding":0},"b":2}"#,
    ];
    for text in cases {
        for wrap in [false, true] {
            let before = json(text);
            let (after, log) = rem(&inst(&before, EXE, wrap).0);
            assert_eq!(after.to_pretty(), before.to_pretty(), "{text} wrap={wrap}");
            assert_ne!(log, Vec::<String>::new());
        }
    }
}

#[test]
fn install_without_wrap_leaves_the_status_line_and_with_wrap_creates_one() {
    assert!(installed("{}", false).get("statusLine").is_none());
    let line = installed("{}", true);
    assert_eq!(
        line.get("statusLine").unwrap().to_compact(),
        r#"{"type":"command","command":"'/opt/ccworld' statusline"}"#
    );
    let mine = json(r#"{"statusLine":{"type":"command","command":"mine"}}"#);
    let (wrapped, log) = inst(&mine, EXE, true);
    assert_eq!(
        command_at(&wrapped),
        Some("'/opt/ccworld' statusline -- 'mine'")
    );
    assert!(log.contains(&"wrap status line: mine".to_string()));
    let (kept, _) = inst(&mine, EXE, false);
    assert_eq!(command_at(&kept), Some("mine"));
}

#[test]
fn a_status_line_without_a_command_or_of_another_type_is_left_alone() {
    let odd = json(r#"{"statusLine":"odd"}"#);
    let e = install(&odd, EXE, true);
    assert_eq!(e.value.get("statusLine").unwrap().as_str(), Some("odd"));
    assert_eq!(
        e.notes,
        ["leave status line alone: it has no command to wrap"]
    );
    assert_eq!(install(&odd, EXE, false).notes, Vec::<String>::new());
    let other = json(r#"{"statusLine":{"type":"static","command":"mine"}}"#);
    let e = install(&other, EXE, true);
    assert_eq!(e.value.get("statusLine"), other.get("statusLine"));
    assert_eq!(e.notes.len(), 1);
    assert!(e.changes.iter().all(|c| !c.contains("status line")));
    // The note does not depend on whether setup was going to wrap: a typeless line gets no
    // question, and the user still has to be told why it is skipped.
    let typeless = json(r#"{"statusLine":{"command":"x"}}"#);
    for wrap in [true, false] {
        let e = install(&typeless, EXE, wrap);
        assert_eq!(
            e.notes,
            ["leave status line alone: its type is not \"command\""]
        );
        assert_eq!(e.value.get("statusLine"), typeless.get("statusLine"));
    }
}

#[test]
fn a_second_install_beside_a_status_line_without_command_has_no_changes() {
    let first = install(&json(r#"{"statusLine":{"padding":2}}"#), EXE, true);
    let second = install(&first.value, EXE, true);
    assert_eq!(second.changes, Vec::<String>::new());
    assert_eq!(second.value, first.value);
    assert_eq!(second.notes.len(), 1);
}

#[test]
fn commands_that_merely_start_with_ours_are_the_users_and_stay_untouched() {
    for cmd in [
        "ccworld hook && say done",
        "/opt/ccworld hook | logger",
        "ccworld hook ; rm x",
        "ccworld hook extra",
    ] {
        let text = format!(
            r#"{{"hooks":{{"Stop":[{{"hooks":[{{"type":"command","command":"{cmd}"}}]}}]}},"statusLine":{{"type":"command","command":"{cmd}"}}}}"#
        );
        let before = json(&text);
        assert!(!is_ccworld_command(cmd, "hook"), "{cmd}");
        assert_eq!(remove(&before).value.to_pretty(), before.to_pretty());
        assert_eq!(remove(&before).changes, Vec::<String>::new());
        let stop = install(&before, EXE, false).value;
        let groups = stop.get("hooks").unwrap().get("Stop").unwrap();
        assert_eq!(groups.as_array().unwrap().len(), 2, "{cmd}");
        assert_eq!(
            groups.as_array().unwrap()[0],
            before
                .get("hooks")
                .unwrap()
                .get("Stop")
                .unwrap()
                .as_array()
                .unwrap()[0]
        );
    }
}

#[test]
fn duplicate_keys_make_install_and_remove_refuse() {
    let text = r#"{"hooks":{"Stop":[{"hooks":[{"command":"mine"}]}],"Stop":[{"hooks":[{"command":"/o/ccworld hook"}]}]}}"#;
    let before = json(text);
    for e in [install(&before, EXE, true), remove(&before)] {
        assert_eq!(e.value, before);
        assert_eq!(e.changes, Vec::<String>::new());
        assert_eq!(e.notes.len(), 1);
        assert!(e.notes[0].contains("duplicate keys"));
    }
}

#[test]
fn remove_leaves_containers_it_did_not_empty() {
    for text in [
        r#"{"hooks":{}}"#,
        r#"{"hooks":{"Stop":[{"matcher":"X","hooks":[]}]}}"#,
    ] {
        let e = remove(&json(text));
        assert_eq!(e.value, json(text));
        assert_eq!(e.changes, Vec::<String>::new());
    }
}

#[test]
fn install_refreshes_every_ccworld_handler_with_current_fields() {
    let old = r#"{"hooks":{"Stop":[
        {"hooks":[{"type":"command","command":"/a/ccworld hook"}]},
        {"hooks":[{"type":"command","command":"'/b/ccworld' hook","async":false,"timeout":600}]}]}}"#;
    let e = install(&json(old), EXE, false);
    let stop = e.value.get("hooks").unwrap().get("Stop").unwrap();
    let stop = stop.as_array().unwrap();
    assert_eq!(stop.len(), 2);
    for group in stop {
        let handler = &group.get("hooks").unwrap().as_array().unwrap()[0];
        assert_eq!(
            handler.get("command").unwrap().as_str(),
            Some("'/opt/ccworld' hook")
        );
        assert_eq!(handler.get("async"), Some(&Value::Bool(true)));
        assert_eq!(handler.get("timeout"), Some(&json("10")));
    }
    assert_eq!(
        e.changes
            .iter()
            .filter(|c| c.starts_with("update hook Stop"))
            .count(),
        2
    );
}

#[test]
fn remove_takes_entries_installed_without_a_timeout() {
    let old = r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"'/x/ccworld' hook","async":true}]}]}}"#;
    let (out, log) = rem(&json(old));
    assert_eq!(out, json("{}"));
    assert_eq!(log, ["remove hook Stop: '/x/ccworld' hook"]);
}

#[test]
fn remove_keeps_a_users_handler_in_a_shared_group() {
    let text =
        r#"{"hooks":{"Stop":[{"hooks":[{"command":"mine"},{"command":"/x/ccworld hook"}]}]}}"#;
    let (out, _) = rem(&json(text));
    assert_eq!(
        out.to_compact(),
        r#"{"hooks":{"Stop":[{"hooks":[{"command":"mine"}]}]}}"#
    );
}

#[test]
fn remove_with_nothing_of_ours_changes_nothing() {
    let text = r#"{"hooks":{"Stop":[]},"statusLine":{"type":"command","command":"mine"}}"#;
    let (out, log) = rem(&json(text));
    assert_eq!(out, json(text));
    assert_eq!(log, Vec::<String>::new());
}

#[test]
fn remove_restores_the_wrapped_status_line_and_deletes_one_ccworld_made() {
    let wrapped = json(r#"{"statusLine":{"command":"'/o/ccworld' statusline -- 'a b'"}}"#);
    let (out, log) = rem(&wrapped);
    assert_eq!(command_at(&out), Some("a b"));
    assert_eq!(log, ["restore status line: a b"]);
    let made = json(r#"{"x":1,"statusLine":{"command":"'/o/ccworld' statusline"}}"#);
    let (out, log) = rem(&made);
    assert_eq!(out, json(r#"{"x":1}"#));
    assert_eq!(log.len(), 1);
}

#[test]
fn a_settings_value_that_is_not_an_object_is_returned_as_it_is() {
    let e = install(&json("[1]"), EXE, true);
    assert_eq!(e.value, json("[1]"));
    assert_eq!(e.changes, Vec::<String>::new());
    assert_eq!(e.notes.len(), 1);
    assert!(e.notes[0].contains("not a JSON object"));
}

#[test]
fn malformed_hooks_are_skipped_with_a_note() {
    let e = install(&json(r#"{"hooks":3}"#), EXE, false);
    assert_eq!(e.value, json(r#"{"hooks":3}"#));
    assert_eq!(e.changes, Vec::<String>::new());
    assert_eq!(e.notes.len(), 1);
    let e = install(&json(r#"{"hooks":{"Stop":5}}"#), EXE, false);
    assert_eq!(e.value.get("hooks").unwrap().get("Stop"), Some(&json("5")));
    assert_eq!(e.notes, ["leave hook Stop alone: it is not a list"]);
    assert_eq!(e.changes.len(), 13);
}

#[test]
fn shell_quote_and_unquote_round_trip() {
    for s in ["a b", "it's", "$(x)", "", "a\\b", "'", "x\ny"] {
        assert_eq!(shell_unquote(&shell_quote(s)).as_deref(), Some(s), "{s:?}");
    }
    assert_eq!(shell_quote("it's"), "'it'\\''s'");
    assert_eq!(shell_unquote("plain").as_deref(), Some("plain"));
    assert_eq!(shell_unquote("two words"), None);
    assert_eq!(shell_unquote("'open"), None);
    assert_eq!(shell_unquote("trail\\"), None);
    assert_eq!(shell_unquote(""), None);
}

#[test]
fn is_ccworld_command_checks_basename_and_subcommand() {
    assert!(is_ccworld_command("'/srv/x/ccworld' hook", "hook"));
    assert!(is_ccworld_command("/opt/ccworld hook", "hook"));
    assert!(!is_ccworld_command("ccworld-other hook", "hook"));
    assert!(!is_ccworld_command("x ccworld hook", "hook"));
    assert!(!is_ccworld_command("/opt/ccworld statusline", "hook"));
    assert!(!is_ccworld_command("/opt/ccworld", "hook"));
    assert!(!is_ccworld_command("", "hook"));
    assert!(!is_ccworld_command("/opt/ccworld hook 'open", "hook"));
}

#[test]
fn valid_exe_refuses_unsafe_paths() {
    assert_eq!(valid_exe(Path::new("/opt/ccworld")), Ok("/opt/ccworld"));
    for bad in ["/o'pt/ccworld", "/opt/cc\nworld", "/opt/\u{1b}[x", ""] {
        assert!(valid_exe(Path::new(bad)).is_err(), "{bad:?}");
    }
    let raw = Path::new(std::ffi::OsStr::from_bytes(b"/o\xffx"));
    assert!(valid_exe(raw).unwrap_err().contains("UTF-8"));
}

#[test]
fn statusline_with_pipes_and_quotes_round_trips() {
    let original = r#"echo "a | b" | sed 's/x/y/' ; echo it's"#;
    let cmd = statusline_command(EXE, Some(original));
    assert_eq!(original_statusline(&cmd), Some(Some(original.to_string())));
    assert_eq!(
        original_statusline(&statusline_command(EXE, None)),
        Some(None)
    );
    assert_eq!(original_statusline("echo hi"), None);
    assert_eq!(original_statusline("/o/ccworld statusline extra"), None);
    assert_eq!(original_statusline("/o/ccworld hook"), None);
    assert_eq!(
        original_statusline("/o/ccworld statusline -- a b"),
        Some(Some("a b".to_string()))
    );
    assert_eq!(original_statusline("/o/ccworld statusline --"), Some(None));
    assert_eq!(original_statusline("/o/ccworld statusline x y"), None);
}

#[test]
fn hooks_installed_needs_every_event() {
    assert!(!hooks_installed(&json("{}")));
    let mut full = installed("{}", false);
    assert!(hooks_installed(&full));
    full.get_mut("hooks").unwrap().remove("PreToolUse");
    assert!(!hooks_installed(&full));
}

#[test]
fn read_hooks_installed_reads_the_file_within_the_cap() {
    let dir = TempDir::new("settings");
    let text = installed("{}", false).to_pretty();
    assert!(read_hooks_installed(&dir.write("ok.json", &text)));
    assert!(!read_hooks_installed(&dir.write("bad.json", "{")));
    assert!(!read_hooks_installed(&dir.path().join("missing.json")));
    let link = dir.path().join("zero.json");
    std::os::unix::fs::symlink("/dev/zero", &link).unwrap();
    assert!(!read_hooks_installed(&link));
    let pad = |extra: usize| {
        let spaces = " ".repeat(usize::try_from(MAX_SETTINGS).unwrap() - text.len() + extra);
        format!("{text}{spaces}")
    };
    assert!(read_hooks_installed(&dir.write("exact.json", &pad(0))));
    assert!(!read_hooks_installed(&dir.write("over.json", &pad(1))));
}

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

/// The matcher of every group of `event` that holds a ccworld hook.
fn matchers_of_ours(v: &Value, event: &str) -> Vec<Option<String>> {
    let groups = v.get("hooks").and_then(|h| h.get(event)).unwrap();
    let ours = |g: &&Value| {
        let hs = g.get("hooks").and_then(Value::as_array).unwrap();
        hs.iter().any(is_ours)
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
fn double_quoted_hook_is_ours_so_install_adds_none_and_remove_takes_it() {
    let text = installed("{}", false).to_pretty();
    let hand = text.replace("'/opt/ccworld' hook", r#"\"/opt/ccworld\" hook"#);
    let before = json(&hand);
    assert!(hooks_installed(&before));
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
    assert!(hooks_installed(&full));
    let pre = format!(r#"[{{"matcher":"AskUserQuestion","hooks":[{OURS}]}}]"#);
    assert!(full.get_mut("hooks").unwrap().set("PreToolUse", json(&pre)));
    assert!(!hooks_installed(&full));
}
