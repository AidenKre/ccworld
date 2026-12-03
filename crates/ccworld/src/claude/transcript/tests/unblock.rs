//! Tests for which `user` lines show a person answered (Decision 10).

use super::*;

fn unblock(line: String) -> Option<u64> {
    run(&[line], ms(100)).last_unblock_ms
}

#[test]
fn a_person_answering_sets_the_unblock_time() {
    assert_eq!(
        unblock(prompt(5, r#","promptSource":"typed""#)),
        Some(ms(5))
    );
    let human = r#","origin":{"kind":"human"},"promptSource":"queued""#;
    assert_eq!(unblock(prompt(6, human)), Some(ms(6)));
    for source in ["user_temporary", "user_abort"] {
        assert_eq!(
            unblock(tool_result(7, &decision("accept", source))),
            Some(ms(7)),
            "{source}"
        );
    }
    for kind in ["user-rejected", "cancelled"] {
        let rest = format!(
            r#"{},"toolDenialKind":"{kind}""#,
            decision("reject", "config")
        );
        assert_eq!(unblock(tool_result(8, &rest)), Some(ms(8)), "{kind}");
    }
    let text = r#"[{"type":"text","text":"[Request interrupted by user for tool use]"}]"#;
    assert_eq!(unblock(user(text, 9, "")), Some(ms(9)));
    let meta = r#","isMeta":true"#;
    assert_eq!(
        unblock(user(r#""[Request interrupted by user]""#, 10, meta)),
        Some(ms(10))
    );
}

#[test]
fn automatic_and_bookkeeping_lines_do_not_unblock() {
    for kind in ["peer", "task-notification"] {
        let rest = format!(r#","origin":{{"kind":"{kind}"}},"promptSource":"system""#);
        assert_eq!(unblock(prompt(5, &rest)), None, "{kind}");
    }
    assert_eq!(unblock(prompt(5, r#","origin":{"from":"x"}"#)), None);
    for d in ["accept", "reject"] {
        assert_eq!(unblock(tool_result(6, &decision(d, "config"))), None, "{d}");
    }
    for kind in [
        "automode-blocked",
        "permission-rule",
        "automode-unavailable",
    ] {
        let rest = format!(
            r#"{},"toolDenialKind":"{kind}""#,
            decision("reject", "config")
        );
        assert_eq!(unblock(tool_result(7, &rest)), None, "{kind}");
    }
    assert_eq!(unblock(tool_result(7, "")), None);
    assert_eq!(unblock(prompt(8, r#","isMeta":true"#)), None);
    assert_eq!(unblock(prompt(8, r#","isCompactSummary":true"#)), None);
    assert_eq!(
        unblock(prompt(8, "").replace(r#""isSidechain":false"#, r#""isSidechain":true"#)),
        None
    );
    assert_eq!(
        unblock(system(
            "informational",
            9,
            r#","content":"[Request interrupted by user]""#
        )),
        None
    );
    assert_eq!(unblock(prompt(8, "").replace(&iso(8), "soon")), None);
    let cut = prompt(8, "");
    assert_eq!(unblock(cut.get(..cut.len() - 2).unwrap().to_owned()), None);
}

/// A tool result over `BIG_USER_LINE` whose output holds `text`.
fn big_result(sec: u64, text: &str, rest: &str) -> String {
    let pad = "z".repeat(100 * 1024);
    let content =
        format!(r#"[{{"tool_use_id":"t1","type":"tool_result","content":"{pad} {text}"}}]"#);
    user(
        &content,
        sec,
        &format!(r#","toolUseResult":{{"stdout":"{pad}"}}{rest}"#),
    )
}

#[test]
fn huge_user_lines_are_read_field_by_field() {
    let abort = big_result(11, "", &decision("cancelled", "user_abort"));
    assert!(abort.len() > BIG_USER_LINE);
    assert_eq!(unblock(abort), Some(ms(11)));
    let interrupted = big_result(
        12,
        "[Request interrupted by user]",
        &decision("accept", "config"),
    );
    assert_eq!(unblock(interrupted), None);
    assert_eq!(
        unblock(big_result(13, "", &decision("accept", "config"))),
        None
    );
    let denied = format!(
        r#"{},"toolDenialKind":"user-rejected""#,
        decision("reject", "config")
    );
    assert_eq!(unblock(big_result(14, "", &denied)), Some(ms(14)));
    let robot = format!(
        r#"{},"toolDenialKind":"automode-blocked""#,
        decision("reject", "config")
    );
    assert_eq!(unblock(big_result(14, "", &robot)), None);
    let pad = "z".repeat(100 * 1024);
    let typed = format!(r#""{pad}""#);
    assert_eq!(
        unblock(user(&typed, 15, r#","origin":{"kind":"human"}"#)),
        Some(ms(15))
    );
    assert_eq!(
        unblock(user(&typed, 15, r#","origin":{"kind":"peer"}"#)),
        None
    );
    assert_eq!(
        unblock(user(
            &typed,
            15,
            r#","origin":{"kind":"human"},"isMeta":true"#
        )),
        None
    );
    assert_eq!(unblock(user(&typed, 15, "")), Some(ms(15)));
    let stopped = format!(r#"[{{"type":"text","text":"{pad} [Request interrupted by user]"}}]"#);
    assert_eq!(unblock(user(&stopped, 17, "")), Some(ms(17)));
    let quoted = r#","origin":{"kind":"peer"},"note":"[Request interrupted by user]""#;
    assert_eq!(unblock(user(&typed, 18, quoted)), None);
    let summary = format!(r#""{pad} [Request interrupted by user]""#);
    assert_eq!(
        unblock(user(&summary, 16, r#","isCompactSummary":true"#)),
        None
    );
}
