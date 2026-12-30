//! Tests for `transcript`: the scanner, replies, compaction and errors here; who answered in
//! `unblock`; whole fixtures, samples, cleaning and the reader in `fixtures`.
//!
//! Every fixture line is hand-written in Claude Code's real key order, with a string-embedded
//! and a nested decoy for `type`, `timestamp` and `toolDenialKind` before the real keys. Values
//! are invented.

use super::*;
use crate::text::clean;

mod cache;
mod debug_log;
mod errors;
mod fixtures;
mod late;
mod members;
mod unblock;

/// The first member of every line: a string that holds keys the reader looks for.
const S: &str = r#""parentUuid":"p \"type\":\"user\",\"timestamp\":\"2001-01-01T00:00:00Z\",\"toolDenialKind\":\"user-rejected\",\"origin\":{}""#;
/// A nested member holding the same keys.
const N: &str = r#""decoy":{"type":"user","timestamp":"2001-01-01T00:00:00Z","toolDenialKind":"user-rejected","isApiErrorMessage":true}"#;

fn iso(sec: u64) -> String {
    format!("2026-01-02T03:{:02}:{:02}.000Z", sec / 60, sec % 60)
}

fn ms(sec: u64) -> u64 {
    parse_iso_ms("2026-01-02T03:00:00.000Z").unwrap() + sec * 1000
}

fn usage(input: u64, created: u64, read: u64, out: u64) -> String {
    format!(
        r#"{{"input_tokens":{input},"cache_creation_input_tokens":{created},"cache_read_input_tokens":{read},"cache_creation":{{"ephemeral_5m_input_tokens":0}},"output_tokens":{out},"service_tier":"standard"}}"#
    )
}

/// An `assistant` line; `usage` is raw JSON or empty for none, `rest` follows `timestamp`.
fn asst(side: bool, id: &str, model: &str, usage: &str, sec: u64, rest: &str) -> String {
    let usage = if usage.is_empty() {
        String::new()
    } else {
        format!(r#","usage":{usage}"#)
    };
    let t = iso(sec);
    format!(
        r#"{{{S},"isSidechain":{side},"message":{{"id":"{id}","type":"message","role":"assistant","model":"{model}",{N},"content":[{{"type":"text","text":"ok"}}],"stop_reason":"end_turn"{usage}}},"requestId":"req_1","type":"assistant","uuid":"a-{id}","timestamp":"{t}","sessionId":"s1"{rest}}}"#
    )
}

fn reply(id: &str, usage: &str, sec: u64) -> String {
    asst(
        false,
        id,
        "claude-test-1",
        usage,
        sec,
        r#","gitBranch":"main""#,
    )
}

/// A `user` line with message `content`; `rest` follows `timestamp`.
fn user(content: &str, sec: u64, rest: &str) -> String {
    let t = iso(sec);
    format!(
        r#"{{{S},"isSidechain":false,{N},"type":"user","message":{{"role":"user",{N},"content":{content}}},"uuid":"u1","timestamp":"{t}"{rest},"gitBranch":"main"}}"#
    )
}

fn prompt(sec: u64, rest: &str) -> String {
    user(r#""fix the bug""#, sec, rest)
}

fn tool_result(sec: u64, rest: &str) -> String {
    let content = r#"[{"tool_use_id":"t1","type":"tool_result","content":"done"}]"#;
    user(
        content,
        sec,
        &format!(r#","toolUseResult":{{"stdout":"x"}}{rest}"#),
    )
}

/// A `permissionDecision` member with this `decision` and `source`.
fn decision(decision: &str, source: &str) -> String {
    format!(
        r#","permissionDecision":{{"decision":"{decision}","source":"{source}","reasonType":"classifier"}}"#
    )
}

/// A `system` line; `rest` follows `subtype`.
fn system(subtype: &str, sec: u64, rest: &str) -> String {
    let t = iso(sec);
    format!(
        r#"{{{S},{N},"type":"system","subtype":"{subtype}"{rest},"timestamp":"{t}","uuid":"y1"}}"#
    )
}

fn compact(trigger: &str, pre: u64, post: u64, sec: u64) -> String {
    let meta = format!(
        r#","compactMetadata":{{"trigger":"{trigger}","preTokens":{pre},"postTokens":{post},"durationMs":9}}"#
    );
    system("compact_boundary", sec, &meta)
}

fn error_line(sec: u64, fields: &str) -> String {
    let rest = format!(r#"{fields},"isApiErrorMessage":true,"gitBranch":"main""#);
    asst(false, "e1", "<synthetic>", &usage(0, 0, 0, 0), sec, &rest)
}

/// Facts after applying `lines` in order at `now_ms`.
fn run(lines: &[String], now_ms: u64) -> TranscriptFacts {
    let mut f = TranscriptFacts::default();
    let mut last = None;
    for line in lines {
        assert!(!line.starts_with(r#"{"type":"#), "fixture rule: {line}");
        apply_line(&mut f, line, now_ms, &mut last);
    }
    f
}

#[test]
fn line_type_finds_the_top_level_key_past_decoys() {
    let line = reply("m1", &usage(1, 2, 3, 4), 1);
    assert_eq!(line_type(&line), Some("assistant"));
    let decoys = r#"{"message":{"type":"message"},"x":"\"type\":\"user\"","type":"assistant"}"#;
    assert_eq!(line_type(decoys), Some("assistant"));
    assert_eq!(line_type(r#"{"x":"a\\","type":"user"}"#), Some("user"));
    assert_eq!(line_type(r#" {"type" : "system" }"#), Some("system"));
    assert_eq!(line_type(&prompt(1, "")), Some("user"));
    assert_eq!(line_type(&system("informational", 1, "")), Some("system"));
}

#[test]
fn line_type_is_none_without_a_plain_string() {
    assert_eq!(
        line_type(r#"{"message":{"type":"message"},"x":"\"type\":\"u\""}"#),
        None
    );
    assert_eq!(line_type(r#"{"type":1}"#), None);
    assert_eq!(top_level_raw(r#"{"type":1}"#, "type"), Some("1"));
    assert_eq!(line_type(r#"{"type":"a\"b"}"#), None);
    assert_eq!(line_type(r#"{"type":"a\\b"}"#), None);
    assert_eq!(line_type(r#"{"type":"user"#), None);
    assert_eq!(line_type(r#"{"type":"user""#), None);
}

#[test]
fn top_level_raw_returns_the_member_value_text() {
    let line = r#"{ "a" : { "b" : [1,{"c":2}] } , "z":"type","type":[3, "]"],"last":{"k":"}"}}"#;
    assert_eq!(top_level_raw(line, "a"), Some(r#"{ "b" : [1,{"c":2}] }"#));
    assert_eq!(top_level_raw(line, "z"), Some(r#""type""#));
    assert_eq!(top_level_raw(line, "type"), Some(r#"[3, "]"]"#));
    assert_eq!(top_level_raw(line, "last"), Some(r#"{"k":"}"}"#));
    assert_eq!(top_level_raw(line, "b"), None);
    assert_eq!(top_level_raw(line, "c"), None);
    assert_eq!(top_level_raw(r#"{"a":"type"}"#, "type"), None);
}

#[test]
fn top_level_raw_rejects_what_is_not_an_object() {
    for line in [
        "",
        "junk",
        r#"["type","x"]"#,
        r#"x{"type":"y"}"#,
        r#""type":"y""#,
    ] {
        assert_eq!(top_level_raw(line, "type"), None, "{line}");
    }
    assert_eq!(top_level_raw(r#"{"a":1]"#, "b"), None);
    assert_eq!(top_level_raw(r#"{"a":1}"#, "b"), None);
    assert_eq!(top_level_raw(r#"{"a":1},"type":"x"}"#, "type"), None);
    assert_eq!(top_level_raw("{\"a\":\n1\t}", "a"), Some("1"));
}

#[test]
fn a_timestamp_after_a_huge_message_is_found() {
    let big = "y".repeat(70 * 1024);
    let line =
        reply("m1", &usage(0, 0, 0, 1), 1).replace(r#""text":"ok""#, &format!(r#""text":"{big}""#));
    assert!(line.len() > 70 * 1024);
    let t = iso(1);
    assert_eq!(
        top_level_raw(&line, "timestamp"),
        Some(format!(r#""{t}""#).as_str())
    );
    assert_eq!(run(&[line], ms(10)).last_line_ms, Some(ms(1)));
}

#[test]
fn one_reply_over_several_lines_counts_once() {
    let mut f = TranscriptFacts::default();
    let mut last = None;
    let first = reply("m1", &usage(10, 20, 30, 5), 1);
    assert!(apply_line(&mut f, &first, ms(10), &mut last));
    for sec in [2, 3] {
        apply_line(
            &mut f,
            &reply("m1", &usage(99, 99, 99, 99), sec),
            ms(10),
            &mut last,
        );
    }
    assert_eq!(f.output, vec![(ms(1), 5)]);
    assert_eq!(f.context_tokens, Some(60));
    assert_eq!(last.as_deref(), Some("m1"));
    apply_line(
        &mut f,
        &reply("m2", &usage(100, 0, 0, 7), 4),
        ms(10),
        &mut last,
    );
    assert_eq!(f.output, vec![(ms(1), 5), (ms(4), 7)]);
    assert_eq!(f.context_tokens, Some(100));
    assert_eq!(f.model.as_deref(), Some("claude-test-1"));
}

#[test]
fn sidechain_and_synthetic_lines_leave_model_and_context() {
    let side = asst(
        true,
        "s1",
        "claude-side",
        &usage(7, 0, 0, 3),
        2,
        r#","gitBranch":"side""#,
    );
    let synth = asst(false, "s2", "<synthetic>", &usage(8, 0, 0, 3), 3, "");
    let f = run(&[reply("m1", &usage(1, 1, 1, 1), 1), side, synth], ms(10));
    assert_eq!(f.model.as_deref(), Some("claude-test-1"));
    assert_eq!(f.branch.as_deref(), Some("main"));
    assert_eq!(f.context_tokens, Some(3));
    assert_eq!(f.output, vec![(ms(1), 1)]);
    assert_eq!(f.last_line_ms, Some(ms(3)));
}

#[test]
fn lines_without_an_id_each_count() {
    let line = |sec| asst(false, "", "m", &usage(1, 0, 0, 2), sec, "").replace(r#""id":"","#, "");
    let f = run(&[line(1), line(2)], ms(10));
    assert_eq!(f.output, vec![(ms(1), 2), (ms(2), 2)]);
}

#[test]
fn compaction_sets_context_and_auto_sets_pre_tokens() {
    let f = run(
        &[
            reply("m1", &usage(5, 5, 5, 1), 1),
            compact("auto", 160_000, 20_000, 2),
        ],
        ms(9),
    );
    assert_eq!(
        (f.context_tokens, f.auto_compact_pre_tokens),
        (Some(20_000), Some(160_000))
    );
    let lines = [
        compact("auto", 160_000, 20_000, 2),
        compact("manual", 90_000, 12_000, 3),
    ];
    let f = run(&lines, ms(9));
    assert_eq!(
        (f.context_tokens, f.auto_compact_pre_tokens),
        (Some(12_000), Some(160_000))
    );
    let f = run(
        &[
            compact("manual", 90_000, 12_000, 3),
            reply("m2", &usage(1, 2, 3, 4), 4),
        ],
        ms(9),
    );
    assert_eq!(
        (f.context_tokens, f.auto_compact_pre_tokens),
        (Some(6), None)
    );
}

#[test]
fn the_latest_compaction_of_either_kind_is_kept_by_its_stamp() {
    let f = run(&[compact("auto", 180_000, 20_000, 2)], ms(9));
    assert_eq!(f.last_compact, Some((ms(2), Some(180_000))));
    let manual = system(
        "compact_boundary",
        5,
        r#","compactMetadata":{"trigger":"manual"}"#,
    );
    let f = run(
        &[compact("auto", 180_000, 20_000, 2), manual.clone()],
        ms(9),
    );
    assert_eq!(f.last_compact, Some((ms(5), None)));
    let f = run(&[manual, compact("auto", 180_000, 20_000, 2)], ms(9));
    assert_eq!(f.last_compact, Some((ms(5), None)));
}

#[test]
fn a_damaged_boundary_leaves_the_kept_compaction() {
    let good = compact("auto", 180_000, 20_000, 2);
    let untimed = compact("manual", 1, 1, 4).replace(&iso(4), "later");
    let text = compact("manual", 1, 1, 5).replace(r#""preTokens":1,"#, r#""preTokens":"big","#);
    let extra = system(
        "compact_boundary",
        6,
        r#","compactMetadata":{"trigger":"manual","preTokens":7,"novel":[1]},"other":1"#,
    );
    let f = run(&[good.clone(), untimed, text], ms(9));
    assert_eq!(f.last_compact, Some((ms(2), Some(180_000))));
    let f = run(&[good, extra], ms(9));
    assert_eq!(f.last_compact, Some((ms(6), Some(7))));
}

#[test]
fn api_errors_and_the_plan_limit() {
    let quota = r#","quotaLimits":{"status":"rejected","rateLimitType":"five_hour","resetsAt":1767400000,"overageStatus":"rejected"}"#;
    let f = run(
        &[
            reply("m1", &usage(1, 1, 1, 1), 1),
            error_line(2, &format!(r#","error":"rate_limit"{quota}"#)),
        ],
        ms(9),
    );
    let hit = QuotaHit {
        window: "five_hour".into(),
        resets_at_s: 1_767_400_000,
        hit_ms: ms(2),
    };
    let expected = ApiError {
        ts_ms: ms(2),
        kind: "rate_limit".into(),
        quota: Some(hit),
    };
    assert_eq!(f.api_error, Some(expected));
    assert_eq!(
        (f.model.as_deref(), f.output.len()),
        (Some("claude-test-1"), 1)
    );
    let kind = |fields: &str| {
        let e = run(&[error_line(4, fields)], ms(9)).api_error.unwrap();
        (e.kind, e.quota, e.ts_ms)
    };
    assert_eq!(
        kind(r#","error":"rate_limit""#),
        ("rate_limit".into(), None, ms(4))
    );
    assert_eq!(
        kind(&format!(r#","error":"server_error"{quota}"#)),
        ("server_error".into(), None, ms(4))
    );
    assert_eq!(kind(""), ("unknown".into(), None, ms(4)));
    let allowed = r#","error":"rate_limit","quotaLimits":{"status":"allowed","rateLimitType":"five_hour","resetsAt":1}"#;
    assert_eq!(kind(allowed).1, None);
    let no_reset = r#","error":"rate_limit","quotaLimits":{"status":"rejected"}"#;
    assert_eq!(kind(no_reset).1, None);
    let no_window = r#","error":"rate_limit","quotaLimits":{"status":"rejected","resetsAt":5}"#;
    assert_eq!(
        kind(no_window).1,
        Some(QuotaHit {
            window: "unknown".into(),
            resets_at_s: 5,
            hit_ms: ms(4),
        })
    );
    let absurd = format!(
        r#","error":"rate_limit","quotaLimits":{{"status":"rejected","resetsAt":{}}}"#,
        u64::MAX
    );
    assert_eq!(kind(&absurd), ("rate_limit".into(), None, ms(4)));
    let real = asst(
        false,
        "e2",
        "claude-x",
        &usage(5, 0, 0, 5),
        3,
        r#","isApiErrorMessage":true"#,
    );
    let f = run(&[real], ms(9));
    assert_eq!((f.model, f.context_tokens, f.output.len()), (None, None, 0));
    assert_eq!(f.api_error.map(|e| e.kind), Some("unknown".to_owned()));
    let untimed = error_line(4, r#","error":"server_error""#).replace(&iso(4), "later");
    assert_eq!(run(&[untimed], ms(9)).api_error, None);
}

#[test]
fn a_change_of_main_model_forgets_the_last_auto_compaction() {
    let pre = |lines: &[String]| run(lines, ms(9)).auto_compact_pre_tokens;
    let first = [
        reply("m1", &usage(5, 5, 5, 1), 1),
        compact("auto", 160_000, 20_000, 2),
    ];
    let then = |line| [first[0].clone(), first[1].clone(), line];
    let other = |side, model| asst(side, "m2", model, &usage(1, 2, 3, 4), 3, "");
    assert_eq!(pre(&then(other(false, "claude-test-2"))), None);
    assert_eq!(pre(&then(other(true, "claude-test-2"))), Some(160_000));
    assert_eq!(pre(&then(other(false, "<synthetic>"))), Some(160_000));
    assert_eq!(
        pre(&then(reply("m2", &usage(1, 2, 3, 4), 3))),
        Some(160_000)
    );
    // The model is not known yet when the replay starts at the boundary.
    let late = [first[1].clone(), reply("m2", &usage(1, 2, 3, 4), 3)];
    assert_eq!(pre(&late), Some(160_000));
}
