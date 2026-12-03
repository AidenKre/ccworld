//! Tests for `text`.

use super::*;

fn ch(n: u32) -> String {
    char::from_u32(n).unwrap().to_string()
}

#[test]
fn clean_strips_escape_sequences() {
    let out = clean("a\u{1b}]52;c;Zm9v\u{7}b");
    assert!(!out.contains('\u{1b}') && !out.contains('\u{7}'));
    assert_eq!(out, "a]52;c;Zm9vb");
}

#[test]
fn clean_removes_ranges_at_both_ends_and_keeps_neighbours() {
    let dropped = [
        (0x0, 0x08),
        (0x0B, 0x1F),
        (0x7F, 0x9F),
        (0x200B, 0x200F),
        (0x202A, 0x202E),
        (0x2060, 0x2064),
        (0x2066, 0x2069),
        (0x300, 0x36F),
        (0xFEFF, 0xFEFF),
        (0xFE0F, 0xFE0F),
    ];
    for (lo, hi) in dropped {
        for n in [lo, hi] {
            assert_eq!(clean(&ch(n)), "", "U+{n:X}");
        }
    }
    for n in [
        0x20, 0xA0, 0x2029, 0x2065, 0x200A, 0x2070, 0x2FF, 0x370, 0xFE10, 0xFEFE, 0xFE0E,
    ] {
        assert_eq!(clean(&ch(n)), ch(n), "U+{n:X}");
    }
}

#[test]
fn clean_turns_wide_ranges_into_question_marks() {
    let wide = [
        (0x1100, 0x115F),
        (0x2E80, 0xA4CF),
        (0xAC00, 0xD7A3),
        (0xF900, 0xFAFF),
        (0xFE30, 0xFE4F),
        (0xFF00, 0xFF60),
        (0xFFE0, 0xFFE6),
        (0x1F300, 0x1FAFF),
        (0x20000, 0x3FFFD),
    ];
    for (lo, hi) in wide {
        assert_eq!(clean(&ch(lo)), "?", "U+{lo:X}");
        assert_eq!(clean(&ch(hi)), "?", "U+{hi:X}");
        // U+FEFF, just below the FF00 range, is a dropped format char instead.
        let below = if lo == 0xFF00 { 0xFEFE } else { lo - 1 };
        assert_eq!(clean(&ch(below)), ch(below), "U+{below:X}");
        assert_eq!(clean(&ch(hi + 1)), ch(hi + 1), "U+{:X}", hi + 1);
    }
}

#[test]
fn clean_turns_newline_and_tab_into_spaces() {
    assert_eq!(clean("a\nb\tc"), "a b c");
}

#[test]
fn clean_keeps_plain_and_accented_text() {
    for s in ["ålborg", "Zürich", "plain ascii-1_2"] {
        assert_eq!(clean(s), s);
    }
    assert_eq!(clean("e\u{301}"), "e");
}

#[test]
fn truncate_cuts_by_chars() {
    assert_eq!(truncate("ålborg-harbour", 6), "ålbor…");
    assert_eq!(truncate("abcdef", 6), "abcdef");
    assert_eq!(truncate("abcdefg", 6), "abcde…");
    assert_eq!(truncate("abc", 0), "");
    assert_eq!(truncate("", 0), "");
    assert_eq!(truncate("abc", 1), "…");
}

#[test]
fn ago_picks_the_unit() {
    let h = 3_600_000;
    assert_eq!(ago(0), "0s");
    assert_eq!(ago(59_999), "59s");
    assert_eq!(ago(60_000), "1m");
    assert_eq!(ago(3_599_999), "59m");
    assert_eq!(ago(h), "1h");
    assert_eq!(ago(47 * h), "47h");
    assert_eq!(ago(48 * h), "2d");
    assert_eq!(ago(100 * h), "4d");
}

#[test]
fn width_of_cleaned_text_is_its_char_count() {
    let cleaned = clean("ålborg \u{1b}[31m日本 e\u{301}\u{1F600} \u{202E}x\n");
    assert_eq!(cleaned, "ålborg [31m?? e? x ");
    assert_eq!(width(&cleaned), cleaned.chars().count());
    assert_eq!(width(&cleaned), 19);
}
