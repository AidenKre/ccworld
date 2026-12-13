//! Tests that the numbers a sequence holds are written in decimal, whatever their length.

use super::push_num;

fn written(n: u32) -> String {
    let mut out = b"<".to_vec();
    push_num(&mut out, n);
    String::from_utf8(out).unwrap_or_default()
}

#[test]
fn a_number_is_written_in_decimal_at_each_length() {
    for n in [
        0,
        1,
        9,
        10,
        11,
        42,
        99,
        100,
        101,
        255,
        256,
        999,
        1000,
        1001,
        1234,
        9999,
        10_000,
        65_535,
        1_000_000,
        u32::MAX,
    ] {
        assert_eq!(written(n), format!("<{n}"), "{n}");
    }
}

#[test]
fn every_number_below_a_thousand_is_written_in_decimal() {
    for n in 0..1100 {
        assert_eq!(written(n), format!("<{n}"), "{n}");
    }
}
