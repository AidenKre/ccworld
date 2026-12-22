//! Tests for the JSON writer and the `Value` accessors and edits: round trips, number text,
//! escapes, rounding and a mutation loop over the parser and writer together.

use std::fmt::Write as _;

use super::*;
use crate::parse;

fn ok(text: &str) -> Value {
    parse(text).unwrap_or_else(|e| panic!("{text:?} should parse: {e}"))
}

fn num(text: &str) -> Value {
    Value::Number(text.to_string())
}

const SETTINGS: &str = r#"{
  "env": {},
  "permissions": {
    "allow": [
      "Bash(ls:*)",
      "Read"
    ],
    "deny": []
  },
  "hooks": {
    "Stop": [
      {
        "matcher": "",
        "hooks": [
          {
            "type": "command",
            "command": "'/x/ccworld' hook",
            "timeout": 10
          }
        ]
      }
    ]
  },
  "verbose": true,
  "model": null
}"#;

#[test]
fn pretty_reproduces_a_claude_style_file_byte_for_byte() {
    assert_eq!(ok(SETTINGS).to_pretty(), SETTINGS);
}

#[test]
fn compact_has_no_whitespace_and_round_trips() {
    let v = ok(r#" { "a" : [ 1 , 2.50 , "x\ty" ] , "b" : { } , "c" : [ ] , "d" : null } "#);
    let text = v.to_compact();
    assert_eq!(text, r#"{"a":[1,2.50,"x\ty"],"b":{},"c":[],"d":null}"#);
    assert_eq!(ok(&text), v);
}

#[test]
fn scalars_write_as_themselves() {
    assert_eq!(Value::Null.to_compact(), "null");
    assert_eq!(Value::Bool(true).to_compact(), "true");
    assert_eq!(Value::Bool(false).to_pretty(), "false");
    assert_eq!(Value::from("a").to_pretty(), "\"a\"");
    assert_eq!(Value::Array(vec![]).to_pretty(), "[]");
    assert_eq!(Value::Object(vec![]).to_pretty(), "{}");
}

#[test]
fn number_text_and_duplicate_keys_survive() {
    let text = r#"{"a":1.0,"b":1e3,"c":-0,"a":2}"#;
    let v = ok(text);
    assert_eq!(v.to_compact(), text);
    assert_eq!(v.get("a"), Some(&num("2")));
}

#[test]
fn quote_escapes_what_json_requires() {
    assert_eq!(quote("a\"b\\c\nd\te"), r#""a\"b\\c\nd\te""#);
    assert_eq!(quote("\u{1}\u{1f}\r\u{8}\u{c}"), r#""\u0001\u001f\r\b\f""#);
    assert_eq!(quote("é日本😀\u{7f}"), "\"é日本😀\u{7f}\"");
    assert_eq!(quote(""), "\"\"");
}

/// The text `quote` is meant to give, one character at a time.
fn quoted_by_character(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if u32::from(c) < 0x20 => write!(out, "\\u{:04x}", u32::from(c)).unwrap(),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[test]
fn quote_cuts_plain_text_from_escapes_at_every_place() {
    let parts = [
        "", "a", "é日", "😀", "\"", "\\", "\n", "\u{1}", "\u{1f}", "\u{8}", "\u{c}", "\u{7f}",
        "x y",
    ];
    for a in parts {
        for b in parts {
            for c in parts {
                let s = format!("{a}{b}{c}");
                assert_eq!(quote(&s), quoted_by_character(&s), "{s:?}");
            }
        }
    }
}

#[test]
fn quote_into_appends_what_quote_returns() {
    let mut out = String::from("x");
    let mut want = String::from("x");
    for s in ["a\"b\\c\nd\te", "\u{1}\u{1f}", "é日本😀", ""] {
        quote_into(s, &mut out);
        want.push_str(&quote(s));
    }
    assert_eq!(out, want);
    assert!(out.len() > 10);
}

#[test]
fn keys_are_quoted_too() {
    let v = Value::Object(vec![("a\"b".into(), Value::Null)]);
    assert_eq!(v.to_compact(), r#"{"a\"b":null}"#);
}

#[test]
fn get_finds_the_last_match_and_none_off_objects() {
    let v = ok(r#"{"a":1,"b":{"c":[true]},"a":2}"#);
    assert_eq!(v.get("a"), Some(&num("2")));
    assert_eq!(v.get("zz"), None);
    assert_eq!(num("1").get("a"), None);
    assert_eq!(v.get_path(&["b", "c"]), Some(&ok("[true]")));
    assert_eq!(v.get_path(&["b", "x"]), None);
    assert_eq!(v.get_path(&["a", "x"]), None);
    assert_eq!(v.get_path(&[]), Some(&v));
}

#[test]
fn accessors_return_none_on_type_mismatch() {
    assert_eq!(Value::from("s").as_str(), Some("s"));
    assert_eq!(Value::Null.as_str(), None);
    assert_eq!(Value::Bool(true).as_bool(), Some(true));
    assert_eq!(Value::Bool(false).as_bool(), Some(false));
    assert_eq!(Value::from("true").as_bool(), None);
    assert_eq!(ok("[1]").as_array(), Some(&[num("1")][..]));
    assert_eq!(ok("{}").as_array(), None);
    assert_eq!(ok("{\"a\":1}").as_object().map(<[_]>::len), Some(1));
    assert_eq!(ok("[]").as_object(), None);
    for v in [Value::Null, Value::from("1"), Value::Bool(true), ok("[1]")] {
        assert_eq!(v.as_u64(), None);
        assert_eq!(v.as_i64(), None);
        assert_eq!(v.as_f64(), None);
        assert_eq!(v.as_u64_rounded(), None);
    }
}

#[test]
fn as_u64_takes_whole_non_negative_numbers() {
    let u = |t: &str| num(t).as_u64();
    assert_eq!(u("0"), Some(0));
    assert_eq!(u("42"), Some(42));
    assert_eq!(u("1.0"), Some(1));
    assert_eq!(u("1e3"), Some(1000));
    assert_eq!(u("12.50e1"), Some(125));
    assert_eq!(u("1E+2"), Some(100));
    assert_eq!(u("0e5"), Some(0));
    assert_eq!(u("-0"), Some(0));
    assert_eq!(u("18446744073709551615"), Some(u64::MAX));
    assert_eq!(u("18446744073709551616"), None);
    assert_eq!(u("-1"), None);
    assert_eq!(u("1.5"), None);
    assert_eq!(u("1e400"), None);
    assert_eq!(u("1e-1"), None);
    assert_eq!(u("1e-400"), None);
    assert_eq!(u("1e99999999999999999999"), None);
}

#[test]
fn as_u64_of_plain_digits_is_what_the_decimal_reading_gives() {
    for text in [
        "0",
        "7",
        "007",
        "000",
        "4294967296",
        "18446744073709551615",
        "18446744073709551616",
        "99999999999999999999",
        "000000000000000000000018446744073709551615",
        "100000000000000000000000",
    ] {
        let slow = num(&format!("{text}.0")).as_u64();
        assert_eq!(num(text).as_u64(), slow, "{text}");
    }
    assert_eq!(num("007").as_u64(), Some(7));
    assert_eq!(Value::Number(String::new()).as_u64(), Some(0));
}

#[test]
fn as_i64_takes_whole_numbers_in_range() {
    let i = |t: &str| num(t).as_i64();
    assert_eq!(i("-1"), Some(-1));
    assert_eq!(i("7"), Some(7));
    assert_eq!(i("-0"), Some(0));
    assert_eq!(i("-2.0e1"), Some(-20));
    assert_eq!(i("-9223372036854775808"), Some(i64::MIN));
    assert_eq!(i("9223372036854775808"), None);
    assert_eq!(i("1.5"), None);
    assert_eq!(i("-1e400"), None);
}

#[test]
fn as_f64_is_none_when_not_finite() {
    assert_eq!(num("1.5").as_f64(), Some(1.5));
    assert_eq!(num("-2e2").as_f64(), Some(-200.0));
    assert_eq!(num("1e400").as_f64(), None);
    assert_eq!(num("-1e400").as_f64(), None);
}

#[test]
fn as_u64_rounded_rounds_half_up_in_decimal() {
    let r = |t: &str| num(t).as_u64_rounded();
    assert_eq!(r("61"), Some(61));
    assert_eq!(r("61.4"), Some(61));
    assert_eq!(r("61.5"), Some(62));
    assert_eq!(r("61.49999"), Some(61));
    assert_eq!(r("0.5"), Some(1));
    assert_eq!(r("0.49"), Some(0));
    assert_eq!(r("0.05"), Some(0));
    assert_eq!(r("0.0"), Some(0));
    assert_eq!(r("6.15e1"), Some(62));
    assert_eq!(r("6.14e1"), Some(61));
    assert_eq!(r("5e-1"), Some(1));
    assert_eq!(r("5e-2"), Some(0));
    assert_eq!(r("123e-2"), Some(1));
    assert_eq!(r("-1"), None);
    assert_eq!(r("-0.4"), Some(0));
    assert_eq!(r("-0.6"), None);
    assert_eq!(r("1e30"), None);
    assert_eq!(r("18446744073709551615"), Some(u64::MAX));
    assert_eq!(r("18446744073709551615.5"), None);
}

#[test]
fn set_replaces_in_place_or_appends() {
    let mut v = ok(r#"{"a":1,"b":2,"a":3}"#);
    assert!(v.set("a", Value::from(9)));
    assert_eq!(v.to_compact(), r#"{"a":1,"b":2,"a":9}"#);
    assert!(v.set("c", Value::Bool(true)));
    assert_eq!(v.to_compact(), r#"{"a":1,"b":2,"a":9,"c":true}"#);
    let mut not_object = Value::Null;
    assert!(!not_object.set("a", Value::Null));
    assert_eq!(not_object, Value::Null);
}

#[test]
fn remove_drops_every_match_and_returns_the_last() {
    let mut v = ok(r#"{"a":1,"b":2,"a":3}"#);
    assert_eq!(v.remove("a"), Some(num("3")));
    assert_eq!(v.to_compact(), r#"{"b":2}"#);
    assert_eq!(v.remove("zz"), None);
    assert_eq!(num("1").remove("a"), None);
}

#[test]
fn get_mut_targets_the_last_duplicate() {
    let mut v = ok(r#"{"a":1,"a":2}"#);
    assert_eq!(v.get_mut("a").map(|x| x.clone()), Some(num("2")));
    if let Some(x) = v.get_mut("a") {
        *x = Value::Null;
    }
    assert_eq!(v.to_compact(), r#"{"a":1,"a":null}"#);
}

#[test]
fn duplicate_keys_are_found_at_any_depth() {
    assert!(!ok(r#"{"a":1,"b":[{"a":1},{"c":2}]}"#).duplicate_keys());
    assert!(!ok("[1,\"a\",null]").duplicate_keys());
    assert!(ok(r#"{"a":1,"b":2,"a":3}"#).duplicate_keys());
    assert!(ok(r#"{"x":{"y":[{"k":1,"k":2}]}}"#).duplicate_keys());
    assert!(ok(r#"[{"k":1,"k":2}]"#).duplicate_keys());
}

#[test]
fn number_constructor_accepts_only_json_numbers() {
    for good in ["0", "-0", "1.50", "1e3", "-12.5E+2", "10", "0.1e-9"] {
        assert_eq!(Value::number(good), Some(num(good)), "{good}");
    }
    for bad in [
        "",
        "-",
        "+1",
        "01",
        "1.",
        ".5",
        "1e",
        "1e+",
        "1,2",
        "1 ",
        " 1",
        "0x1",
        "NaN",
        "1,\"x\":2",
        "--1",
        "1.e3",
        "1e3.5",
    ] {
        assert_eq!(Value::number(bad), None, "{bad:?}");
    }
}

#[test]
fn invalid_number_text_never_reaches_the_output() {
    let inject = Value::Object(vec![("a".into(), num("1,\"x\":2"))]);
    assert_eq!(inject.to_compact(), r#"{"a":null}"#);
    assert_eq!(Value::Array(vec![num("")]).to_pretty(), "[\n  null\n]");
    assert_eq!(ok(&inject.to_compact()).get("x"), None);
}

/// A small linear congruential generator, so the generated values are the same every run.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % (n as u64)).unwrap_or(0)
    }

    fn text(&mut self) -> String {
        const PIECES: [&str; 16] = [
            "a", "Z", " ", "\"", "\\", "\n", "\u{1}", "é", "日", "😀", "/", "\u{7f}", "\r",
            "\u{8}", "\u{c}", "\u{2028}",
        ];
        (0..self.below(6)).map(|_| PIECES[self.below(16)]).collect()
    }

    fn value(&mut self, depth: u32) -> Value {
        let kinds = if depth == 0 { 4 } else { 6 };
        match self.below(kinds) {
            0 => Value::Null,
            1 => Value::Bool(self.below(2) == 0),
            2 => {
                const NUMBERS: [&str; 7] = ["0", "-0", "7", "1.50", "1e3", "-2.5E-4", "123456789"];
                num(NUMBERS[self.below(7)])
            }
            3 => Value::String(self.text()),
            4 => Value::Array((0..self.below(4)).map(|_| self.value(depth - 1)).collect()),
            _ => Value::Object(
                (0..self.below(4))
                    .map(|_| (self.text(), self.value(depth - 1)))
                    .collect(),
            ),
        }
    }
}

#[test]
fn the_writer_and_the_parser_agree_on_what_a_number_is() {
    let accepted = |text: &str| parse(text) == Ok(num(text));
    for text in [
        "-0",
        "1e999",
        "0.0e-0",
        "0e0",
        "-0.0",
        "12345678901234567890123456789",
        "1E+2",
        "0.5",
        "-1e-400",
        "01",
        "1.",
        ".5",
        "-",
        "1e",
        "--1",
        "+1",
        "1e+",
        "0x1",
        "1 2",
        "",
    ] {
        assert_eq!(accepted(text), is_number(text), "{text:?}");
    }
    // Every string up to six characters over the characters a number is made of.
    let alphabet = ['-', '+', '0', '1', '9', '.', 'e'];
    let mut texts = vec![String::new()];
    let mut start = 0;
    for _ in 0..6 {
        let end = texts.len();
        for i in start..end {
            for c in alphabet {
                texts.push(format!("{}{c}", texts[i]));
            }
        }
        start = end;
    }
    for text in &texts {
        assert_eq!(accepted(text), is_number(text), "{text:?}");
    }
}

#[test]
fn generated_values_survive_both_writers() {
    let mut rng = Lcg(0x5851_F42D_4C95_7F2D);
    for _ in 0..4_000 {
        let v = rng.value(4);
        assert_eq!(parse(&v.to_compact()), Ok(v.clone()), "compact {v:?}");
        assert_eq!(parse(&v.to_pretty()), Ok(v), "pretty");
    }
}

#[test]
fn get_mut_edits_in_place() {
    let mut v = ok(r#"{"a":{"n":1},"b":2}"#);
    if let Some(inner) = v.get_mut("a") {
        assert!(inner.set("n", Value::from("x")));
    }
    assert_eq!(v.to_compact(), r#"{"a":{"n":"x"},"b":2}"#);
    assert!(v.get_mut("zz").is_none());
    assert!(Value::Null.get_mut("a").is_none());
}

#[test]
fn from_impls_build_the_matching_variant() {
    assert_eq!(Value::from("a"), Value::String("a".into()));
    assert_eq!(Value::from(String::from("a")), Value::String("a".into()));
    assert_eq!(Value::from(7_u64), num("7"));
    assert_eq!(Value::from(true), Value::Bool(true));
}

struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % (n as u64)).unwrap_or(0)
    }
}

#[test]
fn whatever_parses_writes_back_to_an_equal_value() {
    let fixtures: [&str; 6] = [
        r#"{"type":"assistant","message":{"usage":{"input_tokens":12,"output_tokens":3.5e2}}}"#,
        r#"[1,-0,1.5E-3,true,false,null,"x\tyé😀"]"#,
        r#"{"a":{"a":{"a":[[[],{}],[1,2,3]]}},"a":"dup"}"#,
        r#""\u0001 \\ \" \/ ok""#,
        r#"  [ {"k" : "v" } , [ ] , { } ]  "#,
        r#"{"cwd":"/tmp/x","tools":["a","b"],"n":0,"ok":true,"none":null}"#,
    ];
    let mut rng = XorShift(0x2545_F491_4F6C_DD1D);
    let mut accepted = 0;
    for round in 0..20_000 {
        let mut bytes = fixtures[round % fixtures.len()].as_bytes().to_vec();
        let at = rng.below(bytes.len());
        let byte = u8::try_from(rng.next() % 256).unwrap_or(0);
        match rng.below(3) {
            0 => bytes[at] ^= 1 << rng.below(8),
            1 => bytes.insert(at, byte),
            _ => bytes.truncate(at),
        }
        let text = String::from_utf8_lossy(&bytes);
        if let Ok(v) = parse(&text) {
            accepted += 1;
            assert_eq!(parse(&v.to_compact()), Ok(v.clone()), "compact of {text:?}");
            assert_eq!(parse(&v.to_pretty()), Ok(v), "pretty of {text:?}");
        }
    }
    assert!(accepted > 0);
}
