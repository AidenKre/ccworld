//! Tests for the windowed reader: what it accepts and refuses is what `parse` does, however
//! small the window, and what it refuses for being too long, not UTF-8 or unreadable.

use std::cell::Cell;

use super::super::tests::{MALFORMED, n, nested, ok};
use super::*;
use crate::parse::{MAX_DEPTH, parse};

/// Windows that put an edge at every place of a short token, and one that holds all.
const WINDOWS: [usize; 13] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 16, 33, 64 << 10];

const BIG: u64 = 1 << 30;

/// The value `next` is, put together from its members all the way down.
fn assembled(next: Next<'_, '_>) -> Result<Value, StreamError> {
    let mut members = Vec::new();
    let other = next.members(|key, value| {
        members.push((key, assembled(value)?));
        Ok(())
    })?;
    Ok(other.unwrap_or(Value::Object(members)))
}

/// What `read` makes of `bytes` read `window` at a time, as a text error where `parse` has one.
fn through<T>(
    bytes: &[u8],
    window: usize,
    read: impl FnOnce(Next<'_, '_>) -> Result<T, StreamError>,
) -> Result<T, ParseError> {
    match parse_stream(&mut { bytes }, BIG, window, read) {
        Ok(taken) => Ok(taken),
        Err(StreamError::Text(e)) => Err(e),
        Err(StreamError::Io(e)) => panic!("{e}"),
    }
}

/// The stream gives what `parse` gives, errors and their places too, at every window and
/// whether the members are read, left unread or the whole value is.
fn agrees(text: &str) {
    let whole = parse(text);
    let nothing = whole.clone().map(drop);
    let other = whole.clone().map(|v| v.as_object().is_none().then_some(v));
    for window in WINDOWS {
        let at = format!("{text:?} by {window}");
        assert_eq!(through(text.as_bytes(), window, assembled), whole, "{at}");
        assert_eq!(
            through(text.as_bytes(), window, |_| Ok(())),
            nothing,
            "{at}"
        );
        let unread = through(text.as_bytes(), window, |top| top.members(|_, _| Ok(())));
        assert_eq!(unread, other, "{at}");
    }
}

#[test]
fn members_come_in_source_order_duplicates_and_all() {
    for window in WINDOWS {
        let mut seen = Vec::new();
        let mut inner = Vec::new();
        let text = r#" {"b":1,"a":{"x":[2]},"b":3,"c":4} "#;
        let object = through(text.as_bytes(), window, |top| {
            top.members(|key, next| {
                match key.as_str() {
                    "a" => {
                        next.members(|key, next| {
                            inner.push((key, next.value()?));
                            Ok(())
                        })?;
                    }
                    // Left unread.
                    "c" => {}
                    _ => seen.push((key, next.value()?)),
                }
                Ok(())
            })
        });
        assert_eq!(object, Ok(None), "{window}");
        assert_eq!(
            seen,
            [("b".into(), n("1")), ("b".into(), n("3"))],
            "{window}"
        );
        assert_eq!(
            inner,
            [("x".into(), Value::Array(vec![n("2")]))],
            "{window}"
        );
    }
}

#[test]
fn what_is_not_an_object_has_no_members() {
    for text in ["[{}]", "1", "\"{}\"", "null"] {
        let mut calls = 0;
        let object = through(text.as_bytes(), 1, |top| {
            top.members(|_, _| {
                calls += 1;
                Ok(())
            })
        });
        assert_eq!((object, calls), (Ok(Some(ok(text))), 0), "{text}");
    }
}

#[test]
fn an_error_in_a_member_is_the_texts_error() {
    let text = r#"{"a":1,"b":tru}"#;
    let read = through(text.as_bytes(), 3, |top| {
        top.members(|_, next| next.value().map(drop))
    });
    assert_eq!(read, Err(parse(text).unwrap_err()));
}

#[test]
fn the_stream_accepts_and_refuses_what_parse_does() {
    for text in MALFORMED {
        agrees(text);
    }
    for text in ["\u{feff}{}", " {} ", "{}x", "{\"a\":{\"a\":{}},\"a\":[{}]}"] {
        agrees(text);
    }
    for depth in [MAX_DEPTH - 1, MAX_DEPTH, MAX_DEPTH + 1] {
        agrees(&nested("{\"a\":", "}", depth));
        agrees(&nested("[", "]", depth));
        agrees(&format!("{{\"a\":{}}}", nested("[", "]", depth)));
    }
    let fixture = r#" { "a" : {"b":[1,{"c":null}], "d":"e\n"} , "a":-1.5e3,"f":{} } "#;
    for at in 0..fixture.len() {
        let (head, tail) = fixture.split_at(at);
        agrees(head);
        agrees(&format!(
            "{head}{}",
            tail.chars().skip(1).collect::<String>()
        ));
        for c in ['{', '}', '"', ',', ':', '1', ' '] {
            agrees(&format!("{head}{c}{tail}"));
        }
    }
}

#[test]
fn every_token_cut_by_a_window_edge_is_read_whole() {
    // Surrogate pairs and lone halves at every place, each kind of number and literal, and
    // characters of two, three and four bytes.
    let text = "[ -12.5e+10 , 0 , true , false , null , \"a\\ud83d\\ude00b\" , \"\\ud83d\" ,\
         \"\\ud83dx\" , \"\\ud83d\\u0041\" , \"\\ude00\" , \"\\u00e9\\n\\\\\\\"\\/\" ,\
         \"\u{e9}\u{20ac}\u{1F600}\" , {\"\u{e9}k\":[ ]} , 1e5 ]  \n";
    assert!(parse(text).is_ok());
    for window in 1..=24 {
        agrees_by(text, window);
        for at in 0..text.len() {
            if text.is_char_boundary(at) {
                let (head, tail) = text.split_at(at);
                agrees_by(&format!("{head} {tail}"), window);
            }
        }
    }
}

fn agrees_by(text: &str, window: usize) {
    assert_eq!(
        through(text.as_bytes(), window, assembled),
        parse(text),
        "{text:?} by {window}"
    );
}

#[test]
fn text_that_is_not_utf8_is_refused_wherever_it_is() {
    let good = "{\"a\":\"\u{e9}\u{20ac}\",\"b\":[1]}";
    for window in [1, 2, 3, 4, 7, 64 << 10] {
        let whole = parse_stream(&mut good.as_bytes(), BIG, window, assembled);
        assert!(whole.is_ok(), "{window}");
        for bad in [
            // Inside a string, a lone continuation byte, a cut character, and bytes that are
            // never UTF-8.
            &b"{\"a\":\"x\x80\"}"[..],
            b"{\"a\":\"\xe2\x82\"}",
            b"{\"a\":\"\xff\"}",
            // After the whole value, as trailing white space and as the end of the file.
            b"{\"a\":1} \x80",
            b"{\"a\":1}\n\xc3",
            b"{\"a\":1}\xe2\x82",
        ] {
            let read = parse_stream(&mut { bad }, BIG, window, assembled);
            assert!(
                matches!(read, Err(StreamError::Text(_))),
                "{bad:?} by {window}"
            );
        }
    }
}

#[test]
fn a_cap_is_met_exactly_and_a_byte_over_is_refused() {
    let text = r#"{"a":[1,2,3]}"#;
    let len = text.len() as u64;
    for window in [1, 4, 64 << 10] {
        let read = |bytes: &str, max| parse_stream(&mut bytes.as_bytes(), max, window, assembled);
        assert!(read(text, len).is_ok(), "{window}");
        assert!(
            matches!(read(text, len - 1), Err(StreamError::Text(_))),
            "{window}"
        );
        // The byte over is only white space, and still too many.
        let padded = format!("{text} ");
        assert!(read(&padded, len).is_err(), "{window}");
        assert!(read(&padded, len + 1).is_ok(), "{window}");
    }
}

/// A reader of `bytes` that fails when asked for the byte at `fail`.
struct Failing<'b> {
    bytes: &'b [u8],
    fail: usize,
    at: usize,
}

impl io::Read for Failing<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.fail {
            return Err(io::Error::other("unreadable"));
        }
        let end = (self.at + buf.len()).min(self.fail).min(self.bytes.len());
        let n = end.saturating_sub(self.at);
        buf[..n].copy_from_slice(&self.bytes[self.at..end]);
        self.at = end;
        Ok(n)
    }
}

#[test]
fn a_reader_that_fails_is_an_io_error_even_if_the_text_is_refused_first() {
    // A refused text is told from a failing reader as when the reader is read whole first.
    let texts = [
        r#"{"a":[1,2,3]}"#,
        r#"{"a":tru,"b":[1,2,3]}"#,
        "\u{e9}\u{e9} \u{e9}\u{e9}",
    ];
    for text in texts {
        for window in [1, 3, 64 << 10] {
            for fail in 0..text.len() {
                let mut reader = Failing {
                    bytes: text.as_bytes(),
                    fail,
                    at: 0,
                };
                let read = parse_stream(&mut reader, BIG, window, assembled);
                assert!(
                    matches!(read, Err(StreamError::Io(_))),
                    "{text:?} {fail} {window}"
                );
            }
            // Never reached: the file ends first.
            let mut reader = Failing {
                bytes: text.as_bytes(),
                fail: text.len() + 1,
                at: 0,
            };
            let read = parse_stream(&mut reader, BIG, window, assembled);
            assert_eq!(read.is_ok(), parse(text).is_ok(), "{text:?} {window}");
            assert!(
                !matches!(read, Err(StreamError::Io(_))),
                "{text:?} {window}"
            );
        }
    }
}

#[test]
fn a_reader_that_fails_past_the_cap_is_a_refused_text() {
    let text = r#"{"a":[1,2,3]}"#;
    for window in [1, 5, 64 << 10] {
        let mut reader = Failing {
            bytes: text.as_bytes(),
            fail: text.len(),
            at: 0,
        };
        let read = parse_stream(&mut reader, 4, window, assembled);
        assert!(matches!(read, Err(StreamError::Text(_))), "{window}");
    }
}

/// A reader of `bytes` that counts what it has given.
struct Counting<'b> {
    bytes: &'b [u8],
    given: &'b Cell<usize>,
}

impl io::Read for Counting<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let at = self.given.get();
        let n = buf.len().min(self.bytes.len() - at);
        buf[..n].copy_from_slice(&self.bytes[at..at + n]);
        self.given.set(at + n);
        Ok(n)
    }
}

#[test]
fn a_member_is_read_when_it_is_reached_and_not_the_rest_of_the_file() {
    let members: Vec<String> = (0..2_000)
        .map(|i| format!("\"k{i}\":\"{}\"", "x".repeat(60)))
        .collect();
    let text = format!("{{{}}}", members.join(","));
    let given = Cell::new(0);
    let mut reader = Counting {
        bytes: text.as_bytes(),
        given: &given,
    };
    // Where each member ends in the text.
    let ends: Vec<usize> = members
        .iter()
        .scan(1, |end, m| {
            *end += m.len() + 1;
            Some(*end - 1)
        })
        .collect();
    let mut ahead = 0;
    let mut seen = 0;
    parse_stream(&mut reader, BIG, 256, |top| {
        top.members(|_, next| {
            next.value()?;
            // Read ahead of the member by about a window.
            ahead = ahead.max(given.get().saturating_sub(ends[seen]));
            seen += 1;
            Ok(())
        })
    })
    .unwrap();
    assert_eq!(seen, 2_000);
    assert!(text.len() > 140_000);
    assert!(ahead < 1_024, "{ahead}");
    assert_eq!(given.get(), text.len());
}

#[test]
fn a_member_larger_than_the_window_is_read_whole() {
    let text = format!("{{\"a\":\"{}\"}}", "y".repeat(200_000));
    let value = parse_stream(&mut text.as_bytes(), BIG, 16, assembled).unwrap();
    assert_eq!(
        value.get("a").and_then(Value::as_str).map(str::len),
        Some(200_000)
    );
}
