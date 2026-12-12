//! Tests for reading an OTLP JSON export down to the allowlisted lines.

use super::{Malformed, Record, records};
use crate::claude::telemetry::fixtures::{
    KEPT_LINE, any, api_request_body, body, dropped, int, kept, record, text,
};

fn lines(body: &str) -> Vec<String> {
    records(body.as_bytes())
        .unwrap()
        .into_iter()
        .map(|r| r.line)
        .collect()
}

fn one(attributes: &[String]) -> String {
    let mut found = lines(&body(None, &[record(attributes)]));
    assert_eq!(found.len(), 1, "{found:?}");
    found.remove(0)
}

fn with_job(line: &str, job: &str) -> String {
    format!("{},\"job\":\"{job}\"}}", line.trim_end_matches('}'))
}

#[test]
fn an_api_request_keeps_exactly_the_allowlisted_keys_in_order() {
    let mut attributes = kept("req-1");
    attributes.extend(dropped());
    assert_eq!(
        records(api_request_body("req-1").as_bytes()),
        Ok(vec![Record {
            request_id: Some("req-1".to_string()),
            line: with_job(KEPT_LINE, "job-a"),
        }])
    );
    assert_eq!(one(&attributes), KEPT_LINE);
}

#[test]
fn no_dropped_attribute_name_or_value_survives() {
    let line = lines(&api_request_body("req-1")).remove(0);
    for gone in [
        "user.email",
        "fake-email-value",
        "user.id",
        "uid-fake",
        "user.account_uuid",
        "user.account_id",
        "organization.id",
        "org-fake",
        "host.name",
        "host-fake",
        "host.arch",
        "workspace.host_paths",
        "prompt",
        "tool_input",
        "terminal",
        "fake-service",
        "service.name",
        "event.name",
        "claude_code",
    ] {
        assert!(!line.contains(gone), "{gone} in {line}");
    }
}

#[test]
fn a_whole_number_reads_the_same_in_every_form() {
    let forms = [
        r#"{"intValue":"11"}"#,
        r#"{"intValue":11}"#,
        r#"{"doubleValue":11.0}"#,
        r#"{"doubleValue":11}"#,
        r#"{"stringValue":"11"}"#,
    ];
    let wanted = one(&[text("event.name", "api_request"), int("input_tokens", 11)]);
    assert_eq!(wanted, r#"{"ts":1700000000123,"input_tokens":11}"#);
    for form in forms {
        let attributes = [text("event.name", "api_request"), any("input_tokens", form)];
        assert_eq!(one(&attributes), wanted, "{form}");
    }
}

#[test]
fn a_value_that_is_not_a_whole_non_negative_number_is_left_out() {
    let bare = r#"{"ts":1700000000123}"#;
    for form in [
        r#"{"intValue":"-3"}"#,
        r#"{"intValue":-3}"#,
        r#"{"doubleValue":1.5}"#,
        r#"{"stringValue":"many"}"#,
        r#"{"stringValue":""}"#,
        r#"{"boolValue":true}"#,
        r#"{"intValue":"99999999999999999999"}"#,
        "{}",
        "7",
    ] {
        let attributes = [text("event.name", "api_request"), any("input_tokens", form)];
        assert_eq!(one(&attributes), bare, "{form}");
    }
}

#[test]
fn a_text_field_must_hold_text() {
    let attributes = [
        text("event.name", "api_request"),
        any("model", r#"{"intValue":"5"}"#),
        any("speed", r#"{"boolValue":true}"#),
        any("effort", "null"),
    ];
    assert_eq!(one(&attributes), r#"{"ts":1700000000123}"#);
}

#[test]
fn the_event_is_found_by_its_name_in_any_of_three_places() {
    for name in ["claude_code.api_request", "api_request"] {
        let named = format!(
            r#"{{"eventName":"{name}","attributes":[{}]}}"#,
            int("input_tokens", 1)
        );
        let in_body = format!(
            r#"{{"body":{{"stringValue":"{name}"}},"attributes":[{}]}}"#,
            int("input_tokens", 1)
        );
        let in_attribute = record(&[text("event.name", name), int("input_tokens", 1)]);
        for found in [named, in_body] {
            let got = lines(&body(None, std::slice::from_ref(&found)));
            assert_eq!(got, vec![r#"{"input_tokens":1}"#.to_string()], "{found}");
        }
        assert_eq!(
            lines(&body(None, &[in_attribute])),
            vec![r#"{"ts":1700000000123,"input_tokens":1}"#.to_string()]
        );
    }
}

#[test]
fn another_event_writes_nothing() {
    for name in [
        "claude_code.user_prompt",
        "claude_code.tool_result",
        "api_requests",
        "",
    ] {
        let mut attributes = vec![text("event.name", name)];
        attributes.extend(kept("req-1").into_iter().skip(1));
        let by_attribute = record(&attributes);
        let by_name = format!(
            r#"{{"eventName":"{name}","attributes":[{}]}}"#,
            attributes.join(",")
        );
        let by_body = format!(
            r#"{{"body":{{"stringValue":"{name}"}},"attributes":[{}]}}"#,
            attributes.join(",")
        );
        for other in [by_attribute, by_name, by_body] {
            assert_eq!(
                records(body(None, &[other]).as_bytes()),
                Ok(vec![]),
                "{name}"
            );
        }
    }
    // The name must be a text: a number or a missing one is no api_request.
    let numbered = record(&[any("event.name", r#"{"intValue":"1"}"#)]);
    assert_eq!(records(body(None, &[numbered]).as_bytes()), Ok(vec![]));
    assert_eq!(records(body(None, &[record(&[])]).as_bytes()), Ok(vec![]));
}

#[test]
fn only_the_api_requests_among_other_events_are_kept_in_order() {
    let other = record(&[
        text("event.name", "claude_code.tool_result"),
        text("request_id", "x"),
    ]);
    let first = record(&kept("req-1"));
    let second = record(&kept("req-2"));
    let found = records(body(None, &[other.clone(), first, other, second]).as_bytes()).unwrap();
    let ids: Vec<_> = found.iter().map(|r| r.request_id.as_deref()).collect();
    assert_eq!(ids, [Some("req-1"), Some("req-2")]);
}

#[test]
fn a_missing_field_is_left_out_and_a_bare_event_is_an_empty_object() {
    let bare = r#"{"attributes":[{"key":"event.name","value":{"stringValue":"api_request"}}]}"#;
    assert_eq!(lines(&body(None, &[bare.to_string()])), ["{}"]);
    let line = one(&[text("event.name", "api_request"), text("model", "model-a")]);
    assert_eq!(line, r#"{"ts":1700000000123,"model":"model-a"}"#);
}

#[test]
fn the_time_is_in_milliseconds_from_either_stamp_and_a_zero_stamp_is_no_time() {
    let attributes = format!(r#""attributes":[{}]"#, text("event.name", "api_request"));
    let expect = |stamp: &str, line: &str| {
        let record = format!("{{{stamp}{attributes}}}");
        assert_eq!(lines(&body(None, &[record])), [line], "{stamp}");
    };
    expect(
        r#""timeUnixNano":"1700000000123999999","#,
        r#"{"ts":1700000000123}"#,
    );
    expect(
        r#""timeUnixNano":1700000000123000000,"#,
        r#"{"ts":1700000000123}"#,
    );
    expect(
        r#""timeUnixNano":"0","observedTimeUnixNano":"5000000","#,
        r#"{"ts":5}"#,
    );
    expect(r#""observedTimeUnixNano":"7000000","#, r#"{"ts":7}"#);
    expect(r#""timeUnixNano":"0","#, "{}");
    expect(r#""timeUnixNano":"soon","#, "{}");
    expect(r#""timeUnixNano":"999999","#, r#"{"ts":0}"#);
    expect(r#""timeUnixNano":"1000000","#, r#"{"ts":1}"#);
}

#[test]
fn the_job_is_the_resource_attribute_of_each_resource_only() {
    let with_attribute_job =
        record(&[text("event.name", "api_request"), text("job", "record-job")]);
    let plain = record(&[text("event.name", "api_request")]);
    assert_eq!(
        lines(&body(Some("job-a"), std::slice::from_ref(&plain))),
        [r#"{"ts":1700000000123,"job":"job-a"}"#]
    );
    assert_eq!(
        lines(&body(None, &[with_attribute_job])),
        [r#"{"ts":1700000000123}"#]
    );
    let first = format!(
        r#"{{"resource":{{"attributes":[{}]}},"scopeLogs":[{{"logRecords":[{plain}]}}]}}"#,
        text("job", "one")
    );
    let second = format!(r#"{{"scopeLogs":[{{"logRecords":[{plain}]}}]}}"#);
    let two = format!(r#"{{"resourceLogs":[{first},{second}]}}"#);
    assert_eq!(
        lines(&two),
        [
            r#"{"ts":1700000000123,"job":"one"}"#,
            r#"{"ts":1700000000123}"#
        ]
    );
    let numeric_job = format!(
        r#"{{"resourceLogs":[{{"resource":{{"attributes":[{}]}},"scopeLogs":[{{"logRecords":[{plain}]}}]}}]}}"#,
        any("job", r#"{"intValue":"3"}"#)
    );
    assert_eq!(lines(&numeric_job), [r#"{"ts":1700000000123}"#]);
}

#[test]
fn an_empty_request_id_is_no_request_id_but_stays_in_the_line() {
    let found = records(
        body(
            None,
            &[record(&[
                text("event.name", "api_request"),
                text("request_id", ""),
            ])],
        )
        .as_bytes(),
    )
    .unwrap();
    assert_eq!(found[0].request_id, None);
    assert_eq!(found[0].line, r#"{"ts":1700000000123,"request_id":""}"#);
    let without =
        records(body(None, &[record(&[text("event.name", "api_request")])]).as_bytes()).unwrap();
    assert_eq!(without[0].request_id, None);
}

#[test]
fn text_is_escaped_in_the_line() {
    let line = one(&[
        text("event.name", "api_request"),
        any("model", r#"{"stringValue":"a\"b\\c\nd"}"#),
    ]);
    assert_eq!(line, r#"{"ts":1700000000123,"model":"a\"b\\c\nd"}"#);
}

#[test]
fn a_body_that_is_not_an_export_is_malformed() {
    for bad in [
        &b""[..],
        b"not json",
        b"\xff\xfe",
        b"[]",
        b"7",
        b"null",
        br#"{"resourceLogs":"x"}"#,
        br#"{"resourceLogs":{}}"#,
        br#"{"resourceLogs":[{"scopeLogs":[{"logRecords":[{"attributes":[}]}]}]}"#,
    ] {
        assert_eq!(
            records(bad),
            Err(Malformed),
            "{}",
            String::from_utf8_lossy(bad)
        );
    }
}

#[test]
fn a_valid_object_without_logs_or_with_junk_inside_is_an_empty_export() {
    for ok in [
        "{}",
        r#"{"resourceMetrics":[]}"#,
        r#"{"resourceLogs":[]}"#,
        r#"{"resourceLogs":[1,"x",null,{}]}"#,
        r#"{"resourceLogs":[{"scopeLogs":7}]}"#,
        r#"{"resourceLogs":[{"scopeLogs":[{"logRecords":[1,"x",null,{},{"attributes":5}]}]}]}"#,
    ] {
        assert_eq!(records(ok.as_bytes()), Ok(vec![]), "{ok}");
    }
}

#[test]
fn an_event_name_that_is_present_is_the_only_one_trusted() {
    // A prompt event whose body or attribute claims to be an api_request writes nothing.
    let attributes = [
        text("event.name", "claude_code.api_request"),
        int("input_tokens", 1),
    ]
    .join(",");
    let in_body = format!(
        r#"{{"eventName":"claude_code.user_prompt","body":{{"stringValue":"api_request"}},"attributes":[{attributes}]}}"#
    );
    let in_attribute =
        format!(r#"{{"eventName":"claude_code.user_prompt","attributes":[{attributes}]}}"#);
    for record in [in_body, in_attribute] {
        assert_eq!(records(body(None, &[record]).as_bytes()), Ok(vec![]));
    }
    // An empty eventName is as good as none, and the body or attribute decides.
    let empty = format!(r#"{{"eventName":"","attributes":[{attributes}]}}"#);
    assert_eq!(lines(&body(None, &[empty])), [r#"{"input_tokens":1}"#]);
    // An eventName of the right name is enough whatever the body says.
    let right = format!(
        r#"{{"eventName":"api_request","body":{{"stringValue":"other"}},"attributes":[{}]}}"#,
        int("input_tokens", 1)
    );
    assert_eq!(lines(&body(None, &[right])), [r#"{"input_tokens":1}"#]);
}

#[test]
fn a_text_value_over_256_bytes_is_left_out_and_one_of_256_is_kept() {
    let at = "m".repeat(256);
    let over = "m".repeat(257);
    let line = |value: &str| one(&[text("event.name", "api_request"), text("model", value)]);
    assert_eq!(
        line(&at),
        format!(r#"{{"ts":1700000000123,"model":"{at}"}}"#)
    );
    assert_eq!(line(&over), r#"{"ts":1700000000123}"#);
    // Bytes, not characters: 129 two-byte characters are 258 bytes.
    assert_eq!(line(&"\u{e9}".repeat(129)), r#"{"ts":1700000000123}"#);
}

#[test]
fn a_job_over_128_bytes_is_left_out_and_one_of_128_is_kept() {
    let with = |job: &str| {
        let plain = record(&[text("event.name", "api_request")]);
        lines(&body(Some(job), &[plain]))
    };
    let at = "j".repeat(128);
    assert_eq!(
        with(&at),
        [format!(r#"{{"ts":1700000000123,"job":"{at}"}}"#)]
    );
    assert_eq!(with(&"j".repeat(129)), [r#"{"ts":1700000000123}"#]);
}

#[test]
fn a_request_id_over_256_bytes_is_neither_written_nor_remembered() {
    let found = records(api_request_body(&"r".repeat(257)).as_bytes()).unwrap();
    assert_eq!(found[0].request_id, None);
    assert!(!found[0].line.contains("request_id"), "{}", found[0].line);
    let found = records(api_request_body(&"r".repeat(256)).as_bytes()).unwrap();
    assert_eq!(found[0].request_id, Some("r".repeat(256)));
}
