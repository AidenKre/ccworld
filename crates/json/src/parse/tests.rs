//! Tests for the JSON parser: grammar, surrogates, depth, malformed input and a mutation loop.

use super::*;

pub(super) fn ok(text: &str) -> Value {
    parse(text).unwrap_or_else(|e| panic!("{text:?} should parse: {e}"))
}

fn s(text: &str) -> Value {
    Value::String(text.to_string())
}

pub(super) fn n(text: &str) -> Value {
    Value::Number(text.to_string())
}

#[test]
fn scalars_and_whitespace() {
    assert_eq!(ok(" \t\r\n null "), Value::Null);
    assert_eq!(ok("true"), Value::Bool(true));
    assert_eq!(ok("false"), Value::Bool(false));
    assert_eq!(ok("\"hi\""), s("hi"));
}

#[test]
fn containers_keep_order_and_duplicates() {
    assert_eq!(ok("[]"), Value::Array(vec![]));
    assert_eq!(ok("{}"), Value::Object(vec![]));
    assert_eq!(
        ok("[1, [2],\"x\"]"),
        Value::Array(vec![n("1"), Value::Array(vec![n("2")]), s("x")])
    );
    assert_eq!(
        ok(r#"{"b":1,"a":2,"b":3}"#),
        Value::Object(vec![
            ("b".into(), n("1")),
            ("a".into(), n("2")),
            ("b".into(), n("3")),
        ])
    );
}

#[test]
fn whitespace_inside_containers_is_skipped() {
    let expected = Value::Object(vec![
        ("a".into(), n("1")),
        ("b".into(), Value::Array(vec![])),
    ]);
    assert_eq!(ok("{ \"a\" : 1 , \"b\" :\n[ ] }"), expected);
    assert_eq!(ok("{\n  \"a\": 1,\n  \"b\": [\n  ]\n}\n"), expected);
    assert_eq!(
        ok("[ 1 ,\t2 , { \"k\" : [ true ] } ]"),
        Value::Array(vec![
            n("1"),
            n("2"),
            Value::Object(vec![("k".into(), Value::Array(vec![Value::Bool(true)]))]),
        ])
    );
}

#[test]
fn unterminated_string_reports_end_of_input() {
    assert_eq!(parse("\"abc").unwrap_err().offset, 4);
}

#[test]
fn numbers_keep_their_text() {
    for t in [
        "-0", "0", "1e5", "1.5E-3", "1.0", "1e3", "-12.50", "2E+2", "10",
    ] {
        assert_eq!(ok(t), n(t));
    }
    assert_eq!(ok("[1,-0]"), Value::Array(vec![n("1"), n("-0")]));
}

#[test]
fn bad_numbers_are_errors() {
    for t in [
        "01", "1.", ".5", "+1", "1e", "1e+", "-", "-a", "0x10", "1.e3", "--1",
    ] {
        assert!(parse(t).is_err(), "{t:?}");
    }
}

#[test]
fn trailing_garbage_reports_its_offset() {
    assert_eq!(
        parse("1 x"),
        Err(ParseError {
            offset: 2,
            reason: "trailing characters"
        })
    );
    assert_eq!(parse("01").unwrap_err().offset, 1);
    assert_eq!(parse("[1]]").unwrap_err().offset, 3);
}

#[test]
fn simple_escapes() {
    assert_eq!(ok(r#""\"\\\/\b\f\n\r\t""#), s("\"\\/\u{8}\u{c}\n\r\t"));
    assert_eq!(ok(r#""\u0041\u00e9\u20AC""#), s("A\u{e9}\u{20ac}"));
    assert_eq!(ok(r#""a\u0000b""#), s("a\u{0}b"));
}

#[test]
fn surrogate_pairs_combine() {
    assert_eq!(ok(r#""\ud83d\ude00""#), s("\u{1f600}"));
    assert_eq!(ok(r#""\uD800\uDC00""#), s("\u{10000}"));
    assert_eq!(ok(r#""\udbff\udfff""#), s("\u{10ffff}"));
}

#[test]
fn lone_surrogates_become_replacement() {
    assert_eq!(ok(r#""\ud83d""#), s("\u{fffd}"));
    assert_eq!(ok(r#""\ude00""#), s("\u{fffd}"));
    assert_eq!(ok(r#""\ud83dx""#), s("\u{fffd}x"));
    assert_eq!(ok(r#""\ud83d\u0041""#), s("\u{fffd}A"));
    assert_eq!(ok(r#""\ud83d\n""#), s("\u{fffd}\n"));
    assert_eq!(ok(r#""\ud83d\ud83d\ude00""#), s("\u{fffd}\u{1f600}"));
    assert_eq!(ok(r#""\ude00\ud83d""#), s("\u{fffd}\u{fffd}"));
    assert_eq!(ok(r#""\ud83dxxdc00""#), s("\u{fffd}xxdc00"));
    assert_eq!(ok(r#""\ud83d: dead""#), s("\u{fffd}: dead"));
    assert_eq!(ok(r#""\ud83d\n""#), s("\u{fffd}\n"));
}

#[test]
fn bad_escapes_are_errors() {
    for t in [
        r#""\x""#,
        r#""\u12""#,
        r#""\u12G4""#,
        r#""\ud83d\u12""#,
        r#""\"#,
        r#""\u"#,
    ] {
        assert!(parse(t).is_err(), "{t:?}");
    }
}

#[test]
fn raw_text_passes_through_whole() {
    assert_eq!(
        ok("\"h\u{e9}llo \u{1f600} w\""),
        s("h\u{e9}llo \u{1f600} w")
    );
    assert_eq!(ok("\"a\\nb\\nc\""), s("a\nb\nc"));
}

#[test]
fn control_characters_in_strings_are_errors() {
    assert_eq!(parse("\"a\nb\"").unwrap_err().offset, 2);
    assert!(parse("\"\u{1f}\"").is_err());
}

pub(super) fn nested(open: &str, close: &str, depth: usize) -> String {
    format!("{}0{}", open.repeat(depth), close.repeat(depth))
}

#[test]
fn depth_limit_is_exact() {
    assert!(parse(&nested("[", "]", MAX_DEPTH - 1)).is_ok());
    assert!(parse(&nested("[", "]", MAX_DEPTH)).is_ok());
    let err = parse(&nested("[", "]", MAX_DEPTH + 1)).unwrap_err();
    assert_eq!(err.reason, "nesting too deep");
    assert_eq!(err.offset, MAX_DEPTH);
    assert!(parse(&nested("{\"a\":", "}", MAX_DEPTH)).is_ok());
    assert!(parse(&nested("{\"a\":", "}", MAX_DEPTH + 1)).is_err());
}

#[test]
fn huge_nesting_fails_without_overflow() {
    assert!(parse(&"[".repeat(1_000_000)).is_err());
    assert!(parse(&"{\"a\":".repeat(200_000)).is_err());
    assert!(parse(&"[{\"a\":".repeat(200_000)).is_err());
}

#[test]
fn bom_is_named() {
    let err = parse("\u{feff}{}").unwrap_err();
    assert_eq!(err.offset, 0);
    assert!(err.reason.contains("byte order mark"));
}

#[test]
fn error_display_has_reason_and_offset() {
    let e = ParseError {
        offset: 7,
        reason: "boom",
    };
    assert_eq!(e.to_string(), "boom at byte 7");
}

pub(super) const MALFORMED: &[&str] = &[
    "",
    " ",
    "[",
    "]",
    "{",
    "}",
    "[1,",
    "[1 2]",
    "[,1]",
    "[1,]",
    "{,}",
    "{\"a\"}",
    "{\"a\":}",
    "{\"a\":1,}",
    "{a:1}",
    "{\"a\" 1}",
    "{\"a\":1 \"b\":2}",
    "{1:2}",
    "tru",
    "truee",
    "nul",
    "falsy",
    "True",
    "NaN",
    "Infinity",
    "'a'",
    "\"abc",
    "\"a\\",
    "[\"a\"",
    "{\"a\":[}",
    "[}",
    "{]",
    ":",
    ",",
    "[:]",
    "\"\\ud83d\\",
    "\"\\u",
    "@",
    "/* c */ 1",
    "// c",
    "1 2",
    "[] []",
    "{} x",
    "\u{0}",
    "\"\t\"",
    "[1,2,3",
    "{\"a\":{\"b\":1}",
    "-",
    "1e999x",
    "\"\\uZZZZ\"",
    "nulll",
];

#[test]
fn forty_plus_malformed_inputs_are_errors() {
    assert!(MALFORMED.len() >= 40);
    for t in MALFORMED {
        assert!(parse(t).is_err(), "{t:?}");
    }
}

#[test]
fn every_byte_value_never_panics() {
    for b in 0u8..=255 {
        let alone = String::from_utf8_lossy(&[b]).into_owned();
        assert_eq!(parse(&alone).is_ok(), b.is_ascii_digit(), "byte {b}");
        let mut after = b"{\"a\":\"".to_vec();
        after.push(b);
        assert!(parse(&String::from_utf8_lossy(&after)).is_err(), "byte {b}");
    }
    assert!(parse("{\"a\":\"\u{1}\"}").is_err());
}

fn depth_of(v: &Value) -> usize {
    match v {
        Value::Array(items) => 1 + items.iter().map(depth_of).max().unwrap_or(0),
        Value::Object(m) => 1 + m.iter().map(|(_, v)| depth_of(v)).max().unwrap_or(0),
        _ => 0,
    }
}

#[test]
fn depth_of_counts_levels() {
    assert_eq!(depth_of(&ok("[[1],{\"a\":[]}]")), 3);
    assert_eq!(depth_of(&ok("1")), 0);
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
fn mangled_fixtures_never_panic() {
    let fixtures: [&str; 6] = [
        r#"{"type":"assistant","message":{"usage":{"input_tokens":12,"output_tokens":3.5e2}}}"#,
        r#"[1,-0,1.5E-3,true,false,null,"x\ty\u00e9\ud83d\ude00"]"#,
        r#"{"a":{"a":{"a":[[[],{}],[1,2,3]]}},"a":"dup"}"#,
        r#""\ud83d lone \ude00 and \\ \" \/ ok""#,
        r#"  [ {"k" : "v" } , [ ] , { } ]  "#,
        r#"{"cwd":"/tmp/x","tools":["a","b"],"n":0,"ok":true,"none":null}"#,
    ];
    let mut rng = XorShift(0x9E37_79B9_7F4A_7C15);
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
            assert!(depth_of(&v) <= MAX_DEPTH);
        }
    }
    assert!(accepted > 0);
}
