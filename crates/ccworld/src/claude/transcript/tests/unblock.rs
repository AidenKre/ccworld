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

/// `make(rest)` with a padding member added to `rest` so that the line is `len` bytes long.
fn sized(make: &dyn Fn(&str) -> String, rest: &str, len: usize) -> String {
    let base = make(&format!(r#"{rest},"pad":"""#)).len();
    let line = make(&format!(r#"{rest},"pad":"{}""#, "z".repeat(len - base)));
    assert_eq!(line.len(), len);
    line
}

/// What marks a `user` line that sends no request.
const QUIET: [&str; 4] = [
    r#""isSidechain":true"#,
    r#""isMeta":true"#,
    r#""isCompactSummary":true"#,
    "[Request interrupted",
];

type Make<'a> = &'a dyn Fn(&str) -> String;

#[test]
fn results_are_the_same_on_both_sides_of_the_big_line_size() {
    let interrupt = r#"[{"type":"text","text":"[Request interrupted by user]"}]"#;
    let denied = format!(
        r#"{},"toolDenialKind":"user-rejected""#,
        decision("reject", "config")
    );
    let side =
        |r: &str| user(interrupt, 20, r).replace(r#""isSidechain":false"#, r#""isSidechain":true"#);
    let cases: [(Make, String, bool); 10] = [
        (&|r| prompt(20, r), String::new(), true),
        (
            &|r| prompt(20, r),
            r#","origin":{"kind":"human"}"#.into(),
            true,
        ),
        (
            &|r| prompt(20, r),
            r#","origin":{"kind":"peer"}"#.into(),
            false,
        ),
        (&|r| prompt(20, r), r#","isMeta":true"#.into(), false),
        (
            &|r| prompt(20, r),
            r#","isCompactSummary":true"#.into(),
            false,
        ),
        (
            &|r| tool_result(20, r),
            decision("accept", "user_abort"),
            true,
        ),
        (&|r| tool_result(20, r), decision("accept", "config"), false),
        (&|r| tool_result(20, r), denied, true),
        (&|r| user(interrupt, 20, r), String::new(), true),
        (&side, String::new(), false),
    ];
    for (make, rest, answered) in &cases {
        for len in [BIG_USER_LINE, BIG_USER_LINE + 1] {
            let line = sized(*make, rest, len);
            let want = TranscriptFacts {
                last_line_ms: Some(ms(20)),
                last_unblock_ms: answered.then(|| ms(20)),
                // Only a prompt or a result of the main thread sends the next request, not a
                // subagent's line, a meta or summary line, or an interrupt.
                last_user_ms: (!QUIET.iter().any(|m| line.contains(m))).then(|| ms(20)),
                ..TranscriptFacts::default()
            };
            assert_eq!(run(&[line], ms(30)), want, "{len} {rest}");
        }
    }
}

#[test]
fn other_line_types_read_the_same_past_the_big_line_size() {
    for len in [BIG_USER_LINE, BIG_USER_LINE + 1] {
        let reply = sized(
            &|r| asst(false, "m1", "claude-test-1", &usage(1, 2, 3, 4), 20, r),
            r#","gitBranch":"main""#,
            len,
        );
        let turn = sized(&|r| system("turn_duration", 25, r), "", len);
        let want = TranscriptFacts {
            model: Some("claude-test-1".into()),
            branch: Some("main".into()),
            context_tokens: Some(6),
            output: vec![(ms(20), 4)],
            last_turn_end_ms: Some(ms(25)),
            last_line_ms: Some(ms(25)),
            last_request: Some(crate::claude::transcript::cache::Request {
                sent_ms: ms(20),
                reply_ms: ms(20),
                tokens: 6,
                before_ms: ms(20),
            }),
            ..TranscriptFacts::default()
        };
        assert_eq!(run(&[reply, turn], ms(30)), want, "{len}");
    }
}

#[test]
fn a_tool_result_without_a_tool_use_result_is_not_an_answer_on_either_side_of_the_big_size() {
    // The result has no `toolUseResult` and no decision, so nobody answered it. A huge one
    // must be judged as a short one is.
    let make = |r: &str| {
        user(
            r#"[{"tool_use_id":"t1","type":"tool_result","content":"done"}]"#,
            20,
            r,
        )
    };
    for len in [BIG_USER_LINE, BIG_USER_LINE + 1] {
        assert_eq!(unblock(sized(&make, "", len)), None, "{len}");
    }
}

#[test]
fn a_huge_person_prompt_quoting_a_tool_result_is_still_an_answer() {
    // The prompt's text quotes the tool-result marker with escaped quotes, so it is not a
    // content item. A huge prompt must still count as a person's answer, as a short one does.
    let make = |r: &str| user(r#""\"type\":\"tool_result\"""#, 20, r);
    for len in [BIG_USER_LINE, BIG_USER_LINE + 1] {
        assert_eq!(unblock(sized(&make, "", len)), Some(ms(20)), "{len}");
    }
}
