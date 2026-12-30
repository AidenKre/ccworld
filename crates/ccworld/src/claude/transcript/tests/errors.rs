//! Adversarial API error lines (spec R14): which lines count as an error, which quotas count
//! as a plan limit, and what survives of hostile text in them.

use super::*;

const REJECTED: &str = r#""status":"rejected","rateLimitType":"seven_day""#;

/// The error of one line with these `fields`, read at a late time.
fn err_of(fields: &str) -> Option<ApiError> {
    run(&[error_line(4, fields)], ms(99)).api_error
}

/// The quota of a `rate_limit` line whose `quotaLimits` holds `inner`.
fn quota_of(inner: &str) -> Option<QuotaHit> {
    err_of(&format!(
        r#","error":"rate_limit","quotaLimits":{{{inner}}}"#
    ))?
    .quota
}

/// `s` with every `%` turned into a JSON `\u` escape, so the fixture source stays free of
/// the bidi and invisible characters it feeds the reader.
fn esc(s: &str) -> String {
    s.replace('%', &format!("{}u", '\\'))
}

#[test]
fn a_subagents_error_is_not_the_sessions() {
    let side = asst(
        true,
        "e3",
        "<synthetic>",
        "",
        4,
        r#","error":"server_error","isApiErrorMessage":true"#,
    );
    assert_eq!(run(&[side], ms(99)).api_error, None);
}

#[test]
fn only_a_boolean_true_marks_an_error() {
    for flag in [r#""true""#, "1", "false", "null", r#"{"v":true}"#] {
        let line = error_line(4, r#","error":"server_error""#).replace(
            r#""isApiErrorMessage":true"#,
            &format!(r#""isApiErrorMessage":{flag}"#),
        );
        assert_eq!(run(&[line], ms(99)).api_error, None, "flag {flag}");
    }
}

#[test]
fn a_user_or_system_line_flagged_as_an_error_is_ignored() {
    let rest = r#","error":"server_error","isApiErrorMessage":true"#;
    let lines = [prompt(4, rest), system("informational", 4, rest)];
    for line in lines {
        assert_eq!(
            run(std::slice::from_ref(&line), ms(99)).api_error,
            None,
            "{line}"
        );
    }
}

#[test]
fn a_reset_time_that_is_not_a_whole_second_count_is_no_plan_limit() {
    for reset in [
        "-5",
        "1.5",
        r#""1767400000""#,
        "1e400",
        "18446744073709551616",
        "null",
    ] {
        let q = quota_of(&format!(r#"{REJECTED},"resetsAt":{reset}"#));
        assert_eq!(q, None, "resetsAt {reset}");
    }
}

#[test]
fn a_reset_time_is_kept_whole_up_to_year_9999_and_unknown_past_it() {
    let max = crate::clock::MAX_EPOCH_S;
    let q = quota_of(&format!(r#"{REJECTED},"resetsAt":{max}"#));
    let want = QuotaHit {
        window: "seven_day".into(),
        resets_at_s: max,
        hit_ms: ms(4),
    };
    assert_eq!(q, Some(want));
    for absurd in [max + 1, u64::MAX] {
        assert_eq!(
            quota_of(&format!(r#"{REJECTED},"resetsAt":{absurd}"#)),
            None,
            "resetsAt {absurd}"
        );
    }
}

#[test]
fn only_the_exact_rejected_status_is_a_plan_limit() {
    for status in [
        r#""Rejected""#,
        r#"" rejected""#,
        r#""rejected ""#,
        "true",
        "null",
    ] {
        let q = quota_of(&format!(r#""status":{status},"resetsAt":5"#));
        assert_eq!(q, None, "status {status}");
    }
    assert!(quota_of(r#""status":"rejected","resetsAt":5"#).is_some());
}

#[test]
fn a_quota_on_a_line_whose_error_is_not_a_string_is_ignored() {
    let quota = format!(r#","quotaLimits":{{{REJECTED},"resetsAt":5}}"#);
    for kind in ["7", "null", r#"{"type":"rate_limit"}"#, r#"["rate_limit"]"#] {
        let e = err_of(&format!(r#","error":{kind}{quota}"#)).unwrap();
        assert_eq!(
            (e.kind.as_str(), e.quota),
            ("unknown", None),
            "error {kind}"
        );
    }
}

#[test]
fn hostile_text_in_an_error_is_cleaned() {
    let fields = esc(
        r#","error":"over%001b[31mload%202e%200bed%0007%0301","quotaLimits":{"status":"rejected","resetsAt":5}"#,
    );
    let e = err_of(&fields).unwrap();
    assert_eq!(e.kind, "over[31mloaded");
    assert_eq!(e.quota, None);
    let window = esc(
        r#","error":"rate_limit","quotaLimits":{"status":"rejected","rateLimitType":"five%0000_hour%2066%0301%d83d%de00","resetsAt":5}"#,
    );
    let q = err_of(&window).unwrap().quota.unwrap();
    assert_eq!(q.window, "five_hour?");
}

#[test]
fn an_error_kind_spelled_with_hidden_characters_is_cleaned_to_its_text() {
    let e = err_of(&esc(
        r#","error":"rate%200b_limit","quotaLimits":{"status":"rejected","resetsAt":5}"#,
    ))
    .unwrap();
    assert_eq!(e.kind, "rate_limit");
    let hit = e.quota.unwrap();
    assert_eq!(hit.resets_at_s, 5);
}

#[test]
fn an_error_line_past_the_big_line_size_still_counts() {
    let pad = "x".repeat(BIG_USER_LINE + 10);
    let fields = format!(r#","pad":"{pad}","error":"server_error""#);
    let line = error_line(4, &fields);
    assert!(line.len() > BIG_USER_LINE);
    let e = run(&[line], ms(99)).api_error.unwrap();
    assert_eq!((e.kind.as_str(), e.ts_ms), ("server_error", ms(4)));
}

#[test]
fn the_last_error_line_read_wins_and_a_later_reply_keeps_it() {
    let f = run(
        &[
            error_line(4, r#","error":"rate_limit""#),
            error_line(6, r#","error":"overloaded""#),
            reply("m9", &usage(1, 1, 1, 1), 8),
        ],
        ms(99),
    );
    let e = f.api_error.unwrap();
    assert_eq!((e.kind.as_str(), e.ts_ms), ("overloaded", ms(6)));
    assert_eq!(f.output, vec![(ms(8), 1)]);
}

#[test]
fn a_limit_tried_again_keeps_the_moment_it_was_first_hit() {
    let hit = |sec: u64, reset: u64| {
        let quota = format!(r#"{REJECTED},"resetsAt":{reset}"#);
        error_line(
            sec,
            &format!(r#","error":"rate_limit","quotaLimits":{{{quota}}}"#),
        )
    };
    let last = |lines: &[String]| {
        let e = run(lines, ms(99)).api_error.unwrap();
        (e.ts_ms, e.quota.unwrap().hit_ms)
    };
    assert_eq!(last(&[hit(2, 900)]), (ms(2), ms(2)));
    assert_eq!(last(&[hit(2, 900), hit(5, 900)]), (ms(5), ms(2)));
    let thrice = [hit(2, 900), prompt(4, ""), hit(5, 900), hit(7, 900)];
    assert_eq!(last(&thrice), (ms(7), ms(2)));
    // Another reset time is another limit.
    assert_eq!(last(&[hit(2, 900), hit(5, 901)]), (ms(5), ms(5)));
    // Errors of other kinds between two hits do not make the second a first one.
    let overloaded = error_line(3, r#","error":"overloaded""#);
    let unnamed = error_line(4, r#","error":"rate_limit""#);
    let mixed = [hit(2, 900), overloaded.clone(), unnamed, hit(5, 900)];
    assert_eq!(last(&mixed), (ms(5), ms(2)));
    assert_eq!(
        last(&[hit(2, 900), overloaded, hit(5, 901)]),
        (ms(5), ms(5))
    );
    // An error of another kind names no limit to go on from.
    let plain = error_line(2, r#","error":"server_error""#);
    assert_eq!(last(&[plain, hit(5, 900)]), (ms(5), ms(5)));
}
