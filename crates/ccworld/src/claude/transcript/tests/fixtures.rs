//! Tests over whole old, current and damaged transcripts, the output samples, cleaning and
//! the reader.

use super::*;
use crate::testutil::TempDir;
use std::fs;
use std::io::Write;

#[test]
fn old_fixture() {
    let lines = [
        prompt(1, "").replace(r#","gitBranch":"main""#, ""),
        asst(false, "o1", "claude-old-1", "", 2, ""),
        system("turn_duration", 3, r#","durationMs":1000"#),
    ];
    let expected = TranscriptFacts {
        model: Some("claude-old-1".into()),
        last_unblock_ms: Some(ms(1)),
        last_turn_end_ms: Some(ms(3)),
        last_line_ms: Some(ms(3)),
        last_user_ms: Some(ms(1)),
        ..TranscriptFacts::default()
    };
    assert_eq!(run(&lines, ms(60)), expected);
}

#[test]
fn current_fixture() {
    let snapshot = format!(r#"{{{S},{N},"type":"file-history-snapshot","messageId":"x"}}"#);
    let last_prompt = format!(r#"{{"lastPrompt":"go {S}","type":"last-prompt","sessionId":"s1"}}"#);
    let lines = [
        prompt(1, r#","origin":{"kind":"human"},"promptSource":"typed""#),
        asst(
            false,
            "m1",
            "claude-test-1",
            &usage(100, 200, 300, 40),
            2,
            r#","gitBranch":"feat/x""#,
        ),
        asst(
            false,
            "m1",
            "claude-test-1",
            &usage(100, 200, 300, 40),
            3,
            r#","gitBranch":"feat/x""#,
        ),
        tool_result(4, &decision("accept", "config")),
        asst(
            false,
            "m2",
            "claude-test-2",
            &usage(1000, 0, 500, 60),
            5,
            r#","gitBranch":"feat/x""#,
        ),
        compact("auto", 150_000, 20_000, 6),
        prompt(7, r#","isCompactSummary":true"#),
        error_line(8, r#","error":"server_error","apiErrorStatus":500"#),
        system("informational", 9, r#","content":"note""#),
        system("turn_duration", 10, r#","durationMs":1000"#),
        snapshot,
        last_prompt,
    ];
    let expected = TranscriptFacts {
        model: Some("claude-test-2".into()),
        branch: Some("main".into()),
        context_tokens: Some(20_000),
        output: vec![(ms(2), 40), (ms(5), 60)],
        rate_samples: Vec::new(),
        last_unblock_ms: Some(ms(1)),
        last_turn_end_ms: Some(ms(10)),
        last_line_ms: Some(ms(10)),
        api_error: Some(ApiError {
            ts_ms: ms(8),
            kind: "server_error".into(),
            quota: None,
        }),
        last_quota: None,
        auto_compact_pre_tokens: Some(150_000),
        last_compact: Some((ms(6), Some(150_000))),
        // The compaction summary at 7 sends no request: the clock stays at the tool result at 4.
        last_user_ms: Some(ms(4)),
        last_request: Some(crate::claude::transcript::cache::Request {
            sent_ms: ms(4),
            reply_ms: ms(5),
            tokens: 20_000,
            before_ms: ms(4),
        }),
        cache_life_ms: None,
    };
    assert_eq!(run(&lines, ms(60)), expected);
}

#[test]
fn damaged_fixture() {
    let whole = reply("t1", &usage(1, 1, 1, 1), 2);
    let truncated = whole.get(..whole.len() * 3 / 5).unwrap().to_owned();
    let bad_usage = asst(false, "d1", "claude-d", r#""x""#, 5, r#","gitBranch":"""#);
    let t6 = iso(6);
    let unterminated = format!(r#"{{{S},"type":"user","timestamp":"{t6}","message":"abc"#);
    let quote = prompt(7, "").replace(r#""parentUuid":"p "#, r#""parentUuid":"a \" b "#);
    let numeric = format!(r#"{{{S},"message":{{"type":"message"}},"type":1,"timestamp":"{t6}"}}"#);
    let not_message =
        asst(false, "d2", "m", "", 8, "").replace(r#""message":{"id""#, r#""message":5,"m":{"id""#);
    let lines = [
        "not json at all".to_owned(),
        truncated,
        bad_usage,
        unterminated,
        quote,
        numeric,
        not_message,
        system("compact_boundary", 9, r#","compactMetadata":"x""#),
        format!(r#"{{{S},"type":"system","subtype":"turn_duration"}}"#),
    ];
    let expected = TranscriptFacts {
        model: Some("claude-d".into()),
        last_unblock_ms: Some(ms(7)),
        last_line_ms: Some(ms(9)),
        last_user_ms: Some(ms(7)),
        ..TranscriptFacts::default()
    };
    assert_eq!(run(&lines, ms(60)), expected);
}

#[test]
fn tokens_per_min_counts_the_last_60_seconds() {
    let now = 1_000_000;
    let f = TranscriptFacts {
        rate_samples: vec![(now - 70_000, 600), (now - 40_000, 300)],
        ..Default::default()
    };
    assert_eq!(tokens_per_min(&f, now), 300);
    let edges = vec![
        (now - 60_000, 3000),
        (now - 59_999, 60),
        (now, 30),
        (now + 1, 9000),
    ];
    let f = TranscriptFacts {
        rate_samples: edges,
        ..Default::default()
    };
    assert_eq!(tokens_per_min(&f, now), 90);
    assert_eq!(tokens_per_min(&f, 0), 0);
    let f = TranscriptFacts {
        rate_samples: vec![(now, u64::MAX)],
        ..Default::default()
    };
    assert_eq!(tokens_per_min(&f, now), u32::MAX);
    let f = TranscriptFacts {
        output: vec![(5, 1), (9, 2), (10, 4), (11, 8)],
        ..Default::default()
    };
    assert_eq!(
        (
            output_since(&f, 10),
            output_since(&f, 12),
            output_since(&f, 0)
        ),
        (12, 0, 15)
    );
}

#[test]
fn samples_are_pruned_by_age_and_count() {
    let now = WINDOW_MS + 50;
    let mut f = TranscriptFacts::default();
    push_sample(&mut f, 49, 1, now);
    push_sample(&mut f, 50, 2, now);
    assert_eq!(f.output, vec![(50, 2)]);
    let mut f = TranscriptFacts::default();
    for i in 0..=MAX_SAMPLES as u64 {
        push_sample(&mut f, 100 + i, i, 200);
    }
    assert_eq!(f.output.len(), MAX_SAMPLES);
    assert_eq!(f.output.first(), Some(&(101, 1)));
    let lines = [
        reply("m1", &usage(0, 0, 0, 5), 1),
        reply("m2", &usage(0, 0, 0, 6), 2),
    ];
    assert_eq!(run(&lines, ms(2) + WINDOW_MS).output, vec![(ms(2), 6)]);
}

#[test]
fn strings_are_cleaned_before_they_are_stored() {
    let esc = char::from(0x1b_u8);
    let raw = format!("x{esc}[2J\u{202e}名");
    let json = "x\\u001b[2J\\u202e名";
    let rest = format!(r#","gitBranch":"{json}""#);
    let line = asst(false, "m1", json, &usage(1, 0, 0, 1), 1, &rest);
    let err = error_line(2, &format!(r#","error":"{json}""#));
    let f = run(&[err, line], ms(9));
    let want = clean(&raw);
    assert_ne!(want, raw);
    assert!(!want.contains([esc, '\u{202e}']) && want.contains('名'));
    assert_eq!(f.model.as_deref(), Some(want.as_str()));
    assert_eq!(f.branch.as_deref(), Some(want.as_str()));
    assert_eq!(f.api_error.map(|e| e.kind), Some(want));
}

#[test]
fn apply_line_reports_changes() {
    let mut f = TranscriptFacts::default();
    let mut last = None;
    let end = system("turn_duration", 3, "");
    assert!(apply_line(&mut f, &end, 0, &mut last));
    assert!(!apply_line(&mut f, &end, 0, &mut last));
    let untimed = system("turn_duration", 4, "").replace(&iso(4), "later");
    assert!(!apply_line(&mut f, &untimed, 0, &mut last));
    assert_eq!(f.last_turn_end_ms, Some(ms(3)));
    assert!(!apply_line(&mut f, "junk", 0, &mut last));
    let snapshot = format!(r#"{{{S},"type":"file-history-snapshot"}}"#);
    assert!(!apply_line(&mut f, &snapshot, 0, &mut last));
    let a = reply("m1", &usage(1, 0, 0, 1), 3);
    assert!(apply_line(&mut f, &a, ms(9), &mut last));
    assert!(!apply_line(&mut f, &a, ms(9), &mut last));
    let mut full = TranscriptFacts {
        output: (0..MAX_SAMPLES as u64).map(|_| (ms(3), 1)).collect(),
        ..f.clone()
    };
    full.output[0] = (ms(1), 1);
    let same_last = reply("m3", &usage(1, 0, 0, 1), 3);
    assert!(apply_line(&mut full, &same_last, ms(9), &mut last));
    assert_eq!(full.output.first(), Some(&(ms(3), 1)));
}

fn append(path: &std::path::Path, text: &str) {
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    file.write_all(text.as_bytes()).unwrap();
}

#[test]
fn reader_replays_the_tail_then_follows_appends() {
    let dir = TempDir::new("transcript");
    let path = dir.path().join("s1.jsonl");
    let old = asst(false, "m0", "claude-old", &usage(9, 0, 0, 9), 1, "");
    let new = reply("m1", &usage(1, 2, 3, 4), 2);
    append(&path, &format!("{old}\n{new}\n"));
    let mut r = TranscriptReader::open(path.clone(), new.len() as u64 + 1);
    assert!(r.poll(ms(10)));
    assert_eq!(r.facts().model.as_deref(), Some("claude-test-1"));
    assert_eq!(r.facts().output, vec![(ms(2), 4)]);
    assert!(!r.poll(ms(10)));
    append(&path, &format!("{}\n", reply("m1", &usage(1, 2, 3, 4), 3)));
    assert!(r.poll(ms(10)));
    assert_eq!(r.facts().output, vec![(ms(2), 4)]);
    append(&path, &format!("{}\n", reply("m2", &usage(5, 0, 0, 7), 4)));
    assert!(r.poll(ms(10)));
    assert_eq!(r.facts().context_tokens, Some(5));
    assert_eq!(r.facts().output, vec![(ms(2), 4), (ms(4), 7)]);
    let missing = TranscriptReader::open(dir.path().join("none.jsonl"), 10);
    assert_eq!(missing.facts(), &TranscriptFacts::default());
}
