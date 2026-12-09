//! Tests for `transcript::cache`: the main thread's last request and the cache's life.

use super::*;
use crate::claude::transcript::cache::life_ms;

/// A reply's `usage` that wrote `h1` tokens to the one-hour cache and `m5` to the five-minute
/// one, out of `input + created + read` sent.
fn wrote(created: u64, read: u64, h1: u64, m5: u64) -> String {
    format!(
        r#"{{"input_tokens":3,"cache_creation_input_tokens":{created},"cache_read_input_tokens":{read},"cache_creation":{{"ephemeral_1h_input_tokens":{h1},"ephemeral_5m_input_tokens":{m5}}},"output_tokens":9}}"#
    )
}

fn facts(lines: &[String]) -> TranscriptFacts {
    let mut f = TranscriptFacts::default();
    let mut last = None;
    for l in lines {
        apply_line(&mut f, l, ms(600), &mut last);
    }
    f
}

#[test]
fn a_reply_that_wrote_the_hour_cache_starts_an_hour_from_its_prompt() {
    let f = facts(&[
        prompt(10, ""),
        reply("m1", &wrote(2_000, 150_000, 2_000, 0), 14),
    ]);
    assert_eq!(f.cache_life_ms, Some(3_600_000));
    let r = f.last_request.unwrap();
    assert_eq!((r.sent_ms, r.reply_ms, r.tokens), (ms(10), ms(14), 152_003));
}

#[test]
fn a_five_minute_cache_has_five_minutes_and_a_reply_that_writes_nothing_keeps_it() {
    let f = facts(&[prompt(10, ""), reply("m1", &wrote(900, 60_000, 0, 900), 12)]);
    assert_eq!(f.cache_life_ms, Some(300_000));
    let g = facts(&[
        prompt(10, ""),
        reply("m1", &wrote(900, 60_000, 0, 900), 12),
        tool_result(20, ""),
        reply("m2", &wrote(0, 61_000, 0, 0), 25),
    ]);
    assert_eq!(g.cache_life_ms, Some(300_000));
    assert_eq!(g.last_request.unwrap().sent_ms, ms(20));
}

#[test]
fn without_a_cache_creation_breakdown_the_life_is_unknown() {
    let f = facts(&[prompt(10, ""), reply("m1", &usage(3, 2_000, 90_000, 9), 12)]);
    assert_eq!(f.cache_life_ms, None);
    assert_eq!(f.last_request.unwrap().tokens, 92_003);
}

#[test]
fn a_subagent_neither_sends_the_main_request_nor_keeps_its_cache_warm() {
    let side = asst(true, "s1", "claude-test-1", &wrote(5, 70_000, 5, 0), 40, "");
    let side_user =
        user(r#""look""#, 35, "").replace(r#""isSidechain":false"#, r#""isSidechain":true"#);
    let f = facts(&[
        prompt(10, ""),
        reply("m1", &wrote(2_000, 150_000, 2_000, 0), 14),
        side_user,
        side,
    ]);
    let r = f.last_request.unwrap();
    assert_eq!((r.sent_ms, r.tokens), (ms(10), 152_003));
    assert_eq!(f.last_user_ms, Some(ms(10)));
}

#[test]
fn a_reply_with_no_new_line_before_it_is_sent_at_its_own_time() {
    let f = facts(&[
        prompt(10, ""),
        reply("m1", &wrote(2_000, 150_000, 2_000, 0), 14),
        reply("m2", &wrote(0, 152_000, 0, 0), 30),
    ]);
    assert_eq!(f.last_request.unwrap().sent_ms, ms(30));
    assert_eq!(f.cache_life_ms, Some(3_600_000));
}

#[test]
fn the_life_is_read_from_the_breakdown_alone() {
    let v = |s: &str| ccworld_json::parse(s).unwrap();
    assert_eq!(life_ms(&v(&wrote(9, 0, 9, 0))), Some(3_600_000));
    assert_eq!(life_ms(&v(&wrote(9, 0, 0, 9))), Some(300_000));
    // Any hour-cache write is the hour, whatever else was written beside it.
    assert_eq!(life_ms(&v(&wrote(9, 0, 4, 5))), Some(3_600_000));
    assert_eq!(life_ms(&v(&wrote(9, 0, 5, 4))), Some(3_600_000));
    assert_eq!(life_ms(&v(&wrote(9, 0, 5, 5))), Some(3_600_000));
    assert_eq!(life_ms(&v(&wrote(9_001, 0, 1, 9_000))), Some(3_600_000));
    assert_eq!(life_ms(&v(&wrote(0, 9, 0, 0))), None);
    assert_eq!(life_ms(&v("{}")), None);
}

#[test]
fn a_compaction_leaves_only_its_summary_to_read_again() {
    let f = facts(&[
        prompt(10, ""),
        reply("m1", &wrote(2_000, 156_000, 2_000, 0), 14),
        compact("manual", 158_003, 12_000, 30),
    ]);
    let r = f.last_request.unwrap();
    assert_eq!((r.sent_ms, r.tokens), (ms(10), 12_000));
}

#[test]
fn a_prompt_after_the_last_reply_restarts_the_clock_while_its_request_runs() {
    let sent = facts(&[
        prompt(10, ""),
        reply("m1", &wrote(2_000, 156_000, 2_000, 0), 14),
        prompt(100, ""),
    ]);
    let r = sent.last_request.unwrap();
    assert_eq!(
        (r.sent_ms, r.reply_ms, r.tokens),
        (ms(100), ms(14), 158_003)
    );
    // A request that failed, with no reply, refreshed nothing: the clock goes back.
    let failed = facts(&[
        prompt(10, ""),
        reply("m1", &wrote(2_000, 156_000, 2_000, 0), 14),
        prompt(100, ""),
        error_line(101, r#","error":"server_error","apiErrorStatus":500"#),
    ]);
    assert_eq!(failed.last_request.unwrap().sent_ms, ms(10));
}

#[test]
fn a_small_five_minute_tail_after_a_large_read_is_five_minutes_and_a_one_hour_write_beside_it_is_the_hour()
 {
    let v = |s: &str| ccworld_json::parse(s).unwrap();
    assert_eq!(
        life_ms(&v(&wrote(40, 150_000, 0, 40))),
        Some(300_000),
        "no hour write: the five-minute cache is what it has"
    );
    assert_eq!(
        life_ms(&v(&wrote(2_040, 150_000, 2_000, 40))),
        Some(3_600_000)
    );
}

/// The facts after a prompt and its reply, then `lines`: the clock of the first request.
fn after_reply(lines: &[String]) -> TranscriptFacts {
    let mut all = vec![
        prompt(10, ""),
        reply("m1", &wrote(2_000, 156_000, 2_000, 0), 14),
    ];
    all.extend_from_slice(lines);
    facts(&all)
}

#[test]
fn a_meta_line_does_not_restart_the_clock() {
    let f = after_reply(&[prompt(100, r#","isMeta":true"#)]);
    assert_eq!(f.last_request.unwrap().sent_ms, ms(10));
}

#[test]
fn a_compaction_summary_line_does_not_restart_the_clock() {
    let f = after_reply(&[prompt(100, r#","isCompactSummary":true"#)]);
    assert_eq!(f.last_request.unwrap().sent_ms, ms(10));
}

#[test]
fn an_interrupt_line_does_not_restart_the_clock() {
    let text = r#"[{"type":"text","text":"[Request interrupted by user for tool use]"}]"#;
    for line in [
        user(r#""[Request interrupted by user]""#, 100, ""),
        user(text, 101, ""),
    ] {
        assert_eq!(after_reply(&[line]).last_request.unwrap().sent_ms, ms(10));
    }
    let pad = "z".repeat(100 * 1024);
    let big = user(
        &format!(r#""{pad} [Request interrupted by user]""#),
        102,
        "",
    );
    assert!(big.len() > BIG_USER_LINE);
    assert_eq!(after_reply(&[big]).last_request.unwrap().sent_ms, ms(10));
}

#[test]
fn the_output_of_a_local_command_does_not_restart_the_clock() {
    let out = r#""<local-command-stdout>Compacted</local-command-stdout>""#;
    let err = r#""<local-command-stderr>no</local-command-stderr>""#;
    for line in [user(out, 100, ""), user(err, 101, "")] {
        assert_eq!(after_reply(&[line]).last_request.unwrap().sent_ms, ms(10));
    }
}

#[test]
fn a_real_prompt_and_a_tool_result_still_restart_the_clock_big_or_not() {
    let pad = "z".repeat(100 * 1024);
    let big = user(&format!(r#""{pad}""#), 100, "");
    assert!(big.len() > BIG_USER_LINE);
    assert_eq!(after_reply(&[big]).last_request.unwrap().sent_ms, ms(100));
    assert_eq!(
        after_reply(&[prompt(100, "")])
            .last_request
            .unwrap()
            .sent_ms,
        ms(100)
    );
    // A result that quotes the interrupt text is still a result: a request follows it.
    let quoting = user(
        r#"[{"tool_use_id":"t1","type":"tool_result","content":"[Request interrupted by user]"}]"#,
        101,
        r#","toolUseResult":{"stdout":"x"}"#,
    );
    assert_eq!(
        after_reply(&[quoting]).last_request.unwrap().sent_ms,
        ms(101)
    );
}

#[test]
fn an_error_after_a_prompt_gives_the_clock_back_once_and_only_for_that_prompt() {
    let err = error_line(101, r#","error":"rate_limit""#);
    let f = after_reply(&[prompt(100, ""), err.clone()]);
    assert_eq!(f.last_request.unwrap().sent_ms, ms(10));
    // A second prompt that works restarts it, and an error with no prompt before it changes
    // nothing.
    let g = after_reply(&[prompt(100, ""), err.clone(), prompt(200, "")]);
    assert_eq!(g.last_request.unwrap().sent_ms, ms(200));
    let h = after_reply(&[err]);
    assert_eq!(h.last_request.unwrap().sent_ms, ms(10));
    // Two prompts before the error: both failed with it.
    let i = after_reply(&[prompt(100, ""), prompt(110, ""), error_line(111, "")]);
    assert_eq!(i.last_request.unwrap().sent_ms, ms(10));
}
