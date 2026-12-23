//! Tests for the pieces the history file's writer is put together from: each against the text
//! `ccworld_json` gives for the same value.

use super::*;
use ccworld_json::Value;

#[test]
fn a_number_is_its_decimal_text() {
    for n in [
        0,
        1,
        9,
        10,
        99,
        100,
        12_345,
        u64::from(u32::MAX),
        u64::MAX - 1,
        u64::MAX,
    ] {
        let mut out = String::from("x");
        num(&mut out, n);
        assert_eq!(out, format!("x{n}"));
    }
}

#[test]
fn every_number_to_a_few_thousand_and_each_edge_is_its_decimal_text() {
    let mut edges: Vec<u64> = (0..5_000).collect();
    let mut power = 1_u64;
    while let Some(next) = power.checked_mul(10) {
        edges.extend([power - 1, power, power + 1, power * 5, next - 1]);
        power = next;
    }
    edges.extend([u64::MAX - 1, u64::MAX]);
    for n in edges {
        let mut out = String::new();
        num(&mut out, n);
        assert_eq!(out, n.to_string(), "{n}");
    }
}

#[test]
fn a_key_is_quoted_as_to_string_would() {
    for n in [0, 7, 1_767_322_800, u64::MAX] {
        let mut out = String::new();
        member(&mut out, n);
        assert_eq!(out, format!("\"{n}\":"));
    }
    for n in [0, 20_454, -1, -20_454, i64::MIN, i64::MAX] {
        let mut out = String::new();
        member(&mut out, n);
        assert_eq!(out, format!("\"{n}\":"));
    }
}

#[test]
fn a_hash_is_sixteen_lowercase_hex_digits_in_quotes() {
    for n in [0, 1, 0xab, 0x0123_4567_89ab_cdef, u64::MAX] {
        let mut out = String::new();
        hex16(&mut out, n);
        assert_eq!(out, format!("\"{n:016x}\""));
    }
}

#[test]
fn a_name_is_escaped_as_a_key_is() {
    let mut out = String::new();
    named(&mut out, "a\"b\\\n\u{1}é");
    let key = Value::Object(vec![("a\"b\\\n\u{1}é".to_owned(), Value::Null)]).to_compact();
    assert_eq!(
        out,
        format!(
            "{}:",
            key.strip_suffix(":null}")
                .unwrap()
                .strip_prefix('{')
                .unwrap()
        )
    );
}

#[test]
fn lists_put_commas_between_and_brackets_around() {
    let mut out = String::new();
    numbers(&mut out, &[1, 22, 333]);
    numbers(&mut out, &[]);
    out.push(' ');
    object(&mut out, [(1u64, 2u64), (3, 4)], |out, (k, v)| {
        member(out, k);
        num(out, v);
    });
    object(&mut out, Vec::<u64>::new(), |_, _| {});
    array(&mut out, [5u64], num);
    assert_eq!(out, "[1,22,333][] {\"1\":2,\"3\":4}{}[5]");
}
