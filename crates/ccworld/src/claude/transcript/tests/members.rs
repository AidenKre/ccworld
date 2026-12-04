//! Tests that the one-pass `top_level_members` finds exactly what a separate scan per key
//! finds, on hand-written lines and on seeded random ones.

use super::*;
use crate::world::rng::Rng;

/// The one-key scan `top_level_members` replaced, kept as the reference it must match.
fn one_key<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    let mut str_start = 0;
    let mut expect_key = false;
    let mut found = false;
    let mut value_start = None;
    for (i, c) in line.bytes().enumerate() {
        if in_str {
            if escaped {
                escaped = false;
            } else if c == b'\\' {
                escaped = true;
            } else if c == b'"' {
                in_str = false;
                if expect_key {
                    expect_key = false;
                    found = line.get(str_start..i) == Some(key);
                }
            }
            continue;
        }
        match c {
            b' ' | b'\t' | b'\r' | b'\n' => {}
            _ if depth == 0 && c != b'{' => return None,
            b'"' => {
                in_str = true;
                str_start = i + 1;
            }
            b'{' | b'[' => {
                depth += 1;
                expect_key = depth == 1;
            }
            b':' if depth == 1 && found => value_start = Some(i + 1),
            b',' | b'}' | b']' if depth == 1 => {
                if let Some(start) = value_start {
                    return line.get(start..i).map(str::trim);
                }
                if c != b',' {
                    return None;
                }
                expect_key = true;
            }
            b'}' | b']' => depth -= 1,
            _ => {}
        }
    }
    None
}

const KEYS: [&str; 4] = ["a", "b", "type", "a\\\"b"];

fn assert_same(line: &str) {
    let want = KEYS.map(|k| one_key(line, k));
    assert_eq!(top_level_members(line, KEYS), want, "{line}");
    for (k, w) in KEYS.iter().zip(want) {
        assert_eq!(top_level_raw(line, k), w, "{line} {k}");
    }
}

#[test]
fn every_member_is_found_in_one_pass() {
    let line = r#"{"b":[1,{"a":2}], "x":"\"a\":3" ,"type":"user","a":{"k":"}"}}"#;
    assert_eq!(
        top_level_members(line, KEYS),
        [
            Some(r#"{"k":"}"}"#),
            Some(r#"[1,{"a":2}]"#),
            Some(r#""user""#),
            None
        ]
    );
    assert_eq!(
        top_level_members(r#"{"a":1,"a":2,"b":3}"#, ["a", "b"]),
        [Some("1"), Some("3")]
    );
    assert_eq!(
        top_level_members(r#"{"a":1,"b":"#, ["a", "b"]),
        [Some("1"), None]
    );
    assert_eq!(
        top_level_members(r#"{"a":1]"#, ["a", "b"]),
        [Some("1"), None]
    );
    assert_eq!(
        top_level_members(r#"{"a":1:2,"b":3}"#, ["a", "b"]),
        [Some("2"), Some("3")]
    );
    assert_eq!(
        top_level_members(r#"{"a":1,:2,"b":3}"#, ["a", "b"]),
        [Some("1"), Some("3")]
    );
    assert_eq!(top_level_members(r#"["a",1]"#, ["a"]), [None]);
    assert_eq!(top_level_members(r#"{"a":1}"#, []), []);
}

#[test]
fn hand_written_lines_match_one_scan_per_key() {
    for line in [
        "",
        "{}",
        " { } ",
        r#"{"a":1}"#,
        r#"{"a":1,"a":2}"#,
        r#"{"a" "b":1,"b":2}"#,
        r#"{"a" ,"b":1}"#,
        r#"{"a":1:2}"#,
        r#"{"a":1,:2,"a":3}"#,
        r#"{"a":1},"b":2}"#,
        r#"{"a":[1,"]"],"b":{"type":"x"},"type":"y"}"#,
        r#"{"a\"b":1,"b":"\\","type":"\""}"#,
        r#"{"a":"#,
        r#"{"a":1,"b""#,
        "{\"a\":\n1\t,\"b\" : 2 }",
        r#"x{"a":1}"#,
        r#"["a",1]"#,
        r#"{"a":1]"#,
    ] {
        assert_same(line);
    }
}

#[test]
fn random_lines_match_one_scan_per_key() {
    const TOKENS: [&str; 17] = [
        "{",
        "}",
        "[",
        "]",
        ",",
        ":",
        "\"",
        "\\",
        " ",
        "1",
        "a",
        "\"a\"",
        "\"b\"",
        "\"type\"",
        "\"a\\\"b\"",
        "\"x\"",
        "x",
    ];
    let mut rng = Rng::new(0x5eed_0075);
    for _ in 0..20_000 {
        let mut line = String::from(if rng.below(10) == 0 { "" } else { "{" });
        for _ in 0..rng.below(24) {
            line.push_str(TOKENS[rng.below(17) as usize]);
        }
        assert_same(&line);
    }
}
