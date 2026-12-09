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
    // A reply that wrote both is read by the one it wrote more of; a tie is the hour.
    assert_eq!(life_ms(&v(&wrote(9, 0, 4, 5))), Some(300_000));
    assert_eq!(life_ms(&v(&wrote(9, 0, 5, 4))), Some(3_600_000));
    assert_eq!(life_ms(&v(&wrote(9, 0, 5, 5))), Some(3_600_000));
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
    // A request that failed, with no reply, was still sent.
    let failed = facts(&[
        prompt(10, ""),
        reply("m1", &wrote(2_000, 156_000, 2_000, 0), 14),
        prompt(100, ""),
        error_line(101, r#","error":"server_error","apiErrorStatus":500"#),
    ]);
    assert_eq!(failed.last_request.unwrap().sent_ms, ms(100));
}
