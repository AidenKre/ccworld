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
fn clean_removes_zero_width_and_attaching_chars_at_both_ends() {
    let dropped = [
        (0x0, 0x08),
        (0x0E, 0x1F),
        (0x7F, 0x84),
        (0x86, 0x9F),
        (0xAD, 0xAD),
        (0x300, 0x36F),
        (0x483, 0x489),
        (0x591, 0x5C7),
        (0x610, 0x61A),
        (0x61C, 0x61C),
        (0x64B, 0x65F),
        (0x670, 0x670),
        (0x6D6, 0x6ED),
        (0x900, 0x902),
        (0x93C, 0x93C),
        (0x941, 0x948),
        (0x94D, 0x94D),
        (0x951, 0x957),
        (0x962, 0x963),
        (0xE31, 0xE31),
        (0xE34, 0xE3A),
        (0xE47, 0xE4E),
        (0x180B, 0x180F),
        (0x1AB0, 0x1AFF),
        (0x1DC0, 0x1DFF),
        (0x200B, 0x200F),
        (0x202A, 0x202E),
        (0x2060, 0x2064),
        (0x2066, 0x2069),
        (0x20D0, 0x20FF),
        (0xFE00, 0xFE0F),
        (0xFE20, 0xFE2F),
        (0xFEFF, 0xFEFF),
        (0xE0000, 0xE007F),
        (0xE0100, 0xE01EF),
    ];
    for (lo, hi) in dropped {
        for n in [lo, hi] {
            assert_eq!(clean(&ch(n)), "", "U+{n:X}");
        }
    }
    for n in [0x9B, 0x9D, 0x1B, 0x07, 0xFE0E, 0xFE0F] {
        assert_eq!(clean(&ch(n)), "", "U+{n:X}");
    }
}

#[test]
fn clean_keeps_narrow_ranges_and_replaces_their_outside_neighbours() {
    let narrow = [
        (0x20, 0x7E),
        (0xA0, 0x24F),
        (0x250, 0x2AF),
        (0x370, 0x58F),
        (0x1E00, 0x1EFF),
        (0x2010, 0x2027),
        (0x2030, 0x205E),
        (0x20A0, 0x20CF),
        (0x2100, 0x22FF),
        (0x2500, 0x25FC),
        (0x25FF, 0x25FF),
    ];
    for (lo, hi) in narrow {
        assert_eq!(clean(&ch(lo)), ch(lo), "U+{lo:X}");
        assert_eq!(clean(&ch(hi)), ch(hi), "U+{hi:X}");
    }
    // Outside neighbours: U+007E is kept, so these are the ones just past the ends.
    for n in [
        0x2B0, 0x1D00, 0x1F00, 0x2028, 0x2029, 0x202F, 0x205F, 0x2065, 0x2300, 0x25FD, 0x25FE,
        0x2600, 0x2700,
    ] {
        assert_eq!(clean(&ch(n)), "?", "U+{n:X}");
    }
    for n in [0x2010, 0x007E, 0x00A0, 0x2027, 0x2030] {
        assert_eq!(clean(&ch(n)), ch(n), "U+{n:X}");
    }
    assert_eq!(clean(&ch(0x1F)), "");
    assert_eq!(clean(&ch(0x2F)), ch(0x2F));
}

#[test]
fn clean_keeps_wide_ranges_and_replaces_their_outside_neighbours() {
    let wide = [
        (0x1100, 0x115F),
        (0x3000, 0x303E),
        (0x3041, 0x3096),
        (0x309B, 0x30FF),
        (0x3400, 0x4DBF),
        (0x4E00, 0x9FFF),
        (0xAC00, 0xD7A3),
        (0xF900, 0xFAFF),
        (0xFF01, 0xFF60),
        (0xFFE0, 0xFFE6),
    ];
    for (lo, hi) in wide {
        for n in [lo, hi] {
            assert_eq!(clean(&ch(n)), ch(n), "U+{n:X}");
            assert_eq!(width(&ch(n)), 2, "U+{n:X}");
        }
    }
    for n in [
        0x10FF, 0x1160, 0x303F, 0x3040, 0x3097, 0x33FF, 0x4DC0, 0xA000, 0xABFF, 0xD7A4, 0xF8FF,
        0xFB00, 0xFF00, 0xFF61, 0xFFDF, 0xFFE7,
    ] {
        assert_eq!(clean(&ch(n)), "?", "U+{n:X}");
    }
    assert_eq!(clean("\u{302A}\u{3099}\u{309A}"), "");
}

#[test]
fn clean_turns_emoji_and_symbols_into_question_marks() {
    for n in [
        0x1F300, 0x1F600, 0x1FAFF, 0x20000, 0x3FFFD, 0x1F1E6, 0x2705, 0x2B50, 0x1F000,
    ] {
        assert_eq!(clean(&ch(n)), "?", "U+{n:X}");
    }
}

#[test]
fn cjk_names_are_kept_and_counted_two_cells_each() {
    assert_eq!(clean("日本"), "日本");
    assert_eq!(width("日本"), 4);
    assert_eq!(width("a日"), 3);
}

#[test]
fn truncate_never_splits_a_wide_char() {
    assert_eq!(truncate("日本語", 3), "日…");
    assert_eq!(truncate("日本語", 2), "…");
    assert_eq!(truncate("日本語", 1), "…");
    assert_eq!(truncate("日本語", 6), "日本語");
    assert_eq!(truncate("日本語", 5), "日本…");
    assert_eq!(truncate("a日本", 3), "a…");
    assert_eq!(truncate("日本語", 0), "");
}

#[test]
fn clean_turns_line_breaks_and_tabs_into_spaces() {
    assert_eq!(clean("a\nb\tc"), "a b c");
    assert_eq!(clean("a\rb\u{b}c\u{c}d\u{85}e"), "a b c d e");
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
fn width_of_cleaned_text_counts_wide_chars_twice() {
    let cleaned = clean("ålborg \u{1b}[31m日本 e\u{301}\u{1F600} \u{202E}x\n");
    assert_eq!(cleaned, "ålborg [31m日本 e? x ");
    assert_eq!(width(&cleaned), cleaned.chars().count() + 2);
    assert_eq!(width(&cleaned), 21);
}

#[test]
fn range_tables_are_sorted_and_disjoint() {
    for table in [NARROW, WIDE, DROP] {
        for &(lo, hi) in table {
            assert!(lo <= hi, "U+{lo:X}");
        }
        for pair in table.windows(2) {
            assert!(pair[0].1 < pair[1].0, "U+{:X}", pair[1].0);
        }
    }
}

/// The table search the fast paths replace.
fn cells_by_table(c: char) -> usize {
    if in_table(WIDE, u32::from(c)) { 2 } else { 1 }
}

#[test]
fn cells_agrees_with_the_table_search_for_every_char() {
    for n in 0..=0x11_0000_u32 {
        if let Some(c) = char::from_u32(n) {
            assert_eq!(cells(c), cells_by_table(c), "U+{n:X}");
        }
    }
}

#[test]
fn width_agrees_with_summing_the_cells_of_ascii_and_mixed_text() {
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let pool: Vec<char> = (0x20_u32..0x7F)
        .chain([
            0x09, 0x0A, 0x7F, 0xE5, 0x10FF, 0x1100, 0x115F, 0x1160, 0x65E5, 0xFF01,
        ])
        .filter_map(char::from_u32)
        .collect();
    for round in 0..2000 {
        let len = usize::try_from(next() % 40).unwrap();
        // Every fourth string is pure ASCII so both branches are checked on many inputs.
        let s: String = (0..len)
            .map(|_| {
                let i = usize::try_from(next() % 95).unwrap();
                let j = usize::try_from(next() % u64::try_from(pool.len()).unwrap()).unwrap();
                if round % 4 == 0 { pool[i] } else { pool[j] }
            })
            .collect();
        let expect: usize = s.chars().map(cells_by_table).sum();
        assert_eq!(width(&s), expect, "{s:?}");
    }
    assert_eq!(width(""), 0);
    assert_eq!(width("a\tb"), 3);
}

#[test]
fn is_wide_is_the_table_search_for_every_char() {
    assert_eq!(FIRST_WIDE, WIDE[0].0);
    for c in '\0'..=char::MAX {
        let expected = if in_table(WIDE, u32::from(c)) { 2 } else { 1 };
        assert_eq!(width(c.encode_utf8(&mut [0; 4])), expected, "{c:?}");
        assert_eq!(is_wide(c), expected == 2, "{c:?}");
    }
}
