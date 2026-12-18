//! Tests that `parse_pruned` accepts and refuses what `parse` does, and cuts only what it is told.

use super::{parse_pruned, string_stop};
use crate::{ParseError, Value, parse};

fn n(text: &str) -> Value {
    Value::Number(text.to_string())
}

fn keep_all(_: usize, _: &str) -> bool {
    true
}

fn keep_none(_: usize, _: &str) -> bool {
    false
}

/// Texts that are valid, with every kind of value, escape and layout.
const VALID: &[&str] = &[
    "null",
    " [ ] ",
    "{}",
    r#"{"a":1,"b":[true,false,null,-0.5e+3,"x\n\u00e9\ud83d\ude00\ud800"],"a":{"c":{}}}"#,
    "[[[[1]]],{\"k\":\"v\"}, \"\\\\\" ,0 , 10, 1.5, 2E-2]",
    "{ \"a\" : [ 1 , 2 ] ,\n \"b\" : { \"c\" : \"d\" } }",
    r#"{"e\u0073c":1,"q\"":2,"":3}"#,
];

/// Texts that `parse` refuses, each for a different reason.
const INVALID: &[&str] = &[
    "",
    " ",
    "[",
    "]",
    "[1,]",
    "[1 2]",
    "{\"a\":1,}",
    "{\"a\" 1}",
    "{a:1}",
    "{\"a\":}",
    "{\"a\":1 \"b\":2}",
    "[tru]",
    "[nul]",
    "[01]",
    "[1.]",
    "[1e]",
    "[-]",
    "[+1]",
    "{\"a\":\"\\q\"}",
    "{\"a\":\"\\u12\"}",
    "{\"a\":\"\\u12g4\"}",
    "{\"a\":\"abc",
    "{\"a\":\"a\nb\"}",
    "{\"a\\q\":1}",
    "{\"a\n\":1}",
    "{\"a",
    "[1] x",
    "\u{feff}[1]",
    "[\"a\"",
    "{\"a\":[1,{\"b\":2}}",
];

fn same_verdict(text: &str, keep: &dyn Fn(usize, &str) -> bool) {
    let got = parse_pruned(text, keep).map(drop);
    assert_eq!(got, parse(text).map(drop), "{text:?}");
}

#[test]
fn keeping_everything_gives_what_parse_gives() {
    for text in VALID {
        assert_eq!(parse_pruned(text, &keep_all), parse(text), "{text:?}");
    }
}

#[test]
fn text_parse_refuses_is_refused_the_same_way_whatever_is_dropped() {
    for text in INVALID {
        assert!(parse(text).is_err(), "{text:?}");
        same_verdict(text, &keep_all);
        same_verdict(text, &keep_none);
    }
}

#[test]
fn text_parse_accepts_is_accepted_whatever_is_dropped() {
    for text in VALID {
        same_verdict(text, &keep_none);
    }
}

#[test]
fn one_changed_byte_gets_the_same_verdict_with_everything_dropped() {
    let base = VALID[3];
    for at in 0..base.len() {
        for repl in [
            '"', '\\', ',', ':', '{', '}', '[', ']', '0', '-', 'e', 'u', ' ', '\n', 'x',
        ] {
            let mut text = base.to_string();
            text.replace_range(at..=at, &repl.to_string());
            same_verdict(&text, &keep_none);
            same_verdict(&text, &keep_all);
        }
    }
}

#[test]
fn nesting_is_limited_in_a_dropped_value_as_in_a_kept_one() {
    let deep = |levels: usize| format!("{{\"k\":{}{}}}", "[".repeat(levels), "]".repeat(levels));
    // The object takes one level, so 127 arrays reach the limit exactly.
    assert!(parse_pruned(&deep(127), &keep_none).is_ok());
    let over = deep(128);
    let want: Result<Value, ParseError> = parse(&over);
    assert!(want.is_err());
    assert_eq!(parse_pruned(&over, &keep_none), want);
    let objects = format!("{}1{}", "{\"k\":".repeat(129), "}".repeat(129));
    assert!(parse(&objects).is_err());
    assert_eq!(parse_pruned(&objects, &keep_none), parse(&objects));
    assert_eq!(parse_pruned(&objects, &keep_all), parse(&objects));
}

#[test]
fn a_dropped_member_leaves_the_others_in_order_with_duplicates() {
    let text = r#"{"a":1,"x":[{"a":2}],"b":{"a":3,"y":4},"a":5,"x":6}"#;
    let got = parse_pruned(text, &|_, key| key != "x").unwrap();
    let want = Value::Object(vec![
        ("a".into(), n("1")),
        (
            "b".into(),
            Value::Object(vec![("a".into(), n("3")), ("y".into(), n("4"))]),
        ),
        ("a".into(), n("5")),
    ]);
    assert_eq!(got, want);
}

#[test]
fn the_filter_is_told_the_depth_of_the_object_and_the_unescaped_key() {
    let text = r#"[{"top":{"in":[{"deep":1}]},"e\u0073c":2,"q\"":3}]"#;
    let seen = std::cell::RefCell::new(Vec::new());
    let got = parse_pruned(text, &|depth, key| {
        seen.borrow_mut().push((depth, key.to_string()));
        depth != 1 || key == "esc"
    });
    let want_seen: Vec<(usize, String)> =
        vec![(1, "top".into()), (1, "esc".into()), (1, "q\"".into())];
    assert_eq!(seen.into_inner(), want_seen);
    let want = Value::Array(vec![Value::Object(vec![("esc".into(), n("2"))])]);
    assert_eq!(got, Ok(want));
}

#[test]
fn a_kept_member_is_pruned_inside() {
    let text = r#"{"a":{"b":1,"c":"s"},"d":[{"b":2,"e":3}]}"#;
    let got = parse_pruned(text, &|depth, key| depth == 0 || key == "b").unwrap();
    let want = Value::Object(vec![
        ("a".into(), Value::Object(vec![("b".into(), n("1"))])),
        (
            "d".into(),
            Value::Array(vec![Value::Object(vec![("b".into(), n("2"))])]),
        ),
    ]);
    assert_eq!(got, want);
}

/// The byte-by-byte answer `string_stop` must give.
fn walked(b: &[u8], from: usize) -> Option<usize> {
    let rest = b.get(from..)?;
    let at = rest
        .iter()
        .position(|&c| c == b'"' || c == b'\\' || c < 0x20)?;
    Some(from + at)
}

#[test]
fn the_stop_is_the_first_quote_backslash_or_control_byte_whatever_surrounds_it() {
    // Bytes next to the three kinds of stop in value, and ones that look like them in one bit.
    let bytes = [
        b'a', b' ', 0x21, b'"', 0x23, 0x5b, b'\\', 0x5d, 0x00, 0x0a, 0x1f, 0x7f, 0x80, 0xa2, 0xdc,
        0xff, 0x9f,
    ];
    let mut seed: u32 = 7;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        usize::try_from(seed >> 16).unwrap() % bytes.len()
    };
    for len in 0..40 {
        for round in 0..60 {
            let mut buf: Vec<u8> = (0..len).map(|_| bytes[next()]).collect();
            // Most rounds are mostly plain text, so that a hit lands deep in a chunk.
            if round % 3 != 0 {
                for c in buf.iter_mut().filter(|c| **c != b'a' && round % 5 != 0) {
                    *c = b'a';
                }
                if let Some(at) = buf.len().checked_sub(1 + next() % 9) {
                    buf[at] = bytes[next()];
                }
            }
            for from in 0..=len + 1 {
                assert_eq!(
                    string_stop(&buf, from),
                    walked(&buf, from),
                    "{buf:?} {from}"
                );
            }
        }
    }
}

#[test]
fn a_hit_in_every_place_of_plain_text_is_found_there() {
    for len in 0..40 {
        for stop in [b'"', b'\\', 0x1f, 0x00] {
            for at in 0..len {
                let mut buf = vec![b'a'; len];
                buf[at] = stop;
                assert_eq!(string_stop(&buf, 0), Some(at), "{len} {at}");
                assert_eq!(string_stop(&buf, at), Some(at));
                assert_eq!(string_stop(&buf, at + 1), None);
            }
        }
        assert_eq!(string_stop(&vec![b' '; len], 0), None);
        assert_eq!(string_stop(&vec![b'a'; len], len + 1), None);
    }
}
