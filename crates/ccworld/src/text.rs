//! Plain-text helpers shared by the model and the UI: `clean`, `truncate`, `ago`, `width`.
//!
//! Must not know: sessions, the terminal.

/// Sorted, disjoint ranges that take no cell of their own: format characters, bidi controls,
/// combining marks and variation selectors. They are removed outright.
const DROP: &[(u32, u32)] = &[
    (0x00, 0x1F),
    (0x7F, 0x9F),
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

/// Sorted, disjoint ranges known to take exactly one cell. Anything outside them (wide
/// characters, emoji, unassigned code points) is replaced, so width is right by construction.
const NARROW: &[(u32, u32)] = &[
    (0x20, 0x7E),
    (0xA0, 0x24F),
    (0x250, 0x2AF),
    (0x370, 0x58F),
    (0x1E00, 0x1EFF),
    (0x2010, 0x2027),
    (0x2030, 0x205E),
    (0x20A0, 0x20CF),
    (0x2100, 0x214F),
    (0x2150, 0x218F),
    (0x2190, 0x21FF),
    (0x2200, 0x22FF),
    (0x2500, 0x257F),
    (0x2580, 0x259F),
    (0x25A0, 0x25FC),
    (0x25FF, 0x25FF),
];

fn in_table(table: &[(u32, u32)], n: u32) -> bool {
    table
        .binary_search_by(|&(lo, hi)| {
            if n < lo {
                std::cmp::Ordering::Greater
            } else if n > hi {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

fn clean_char(c: char) -> Option<char> {
    let n = u32::from(c);
    if (0x20..0x7F).contains(&n) {
        return Some(c);
    }
    // Line and page breaks become spaces; the rest of C0/C1 is removed.
    if matches!(n, 0x09..=0x0D | 0x85) {
        return Some(' ');
    }
    if in_table(DROP, n) {
        return None;
    }
    Some(if in_table(NARROW, n) { c } else { '?' })
}

/// Makes text from another program safe to draw: removes controls, escapes, bidi and
/// zero-width characters and combining marks, turns line breaks and tabs into spaces, and
/// replaces every char not known to be one cell wide with `?`. Afterwards one char occupies
/// exactly one cell.
#[must_use]
pub fn clean(s: &str) -> String {
    s.chars().filter_map(clean_char).collect()
}

/// Cuts `s` to at most `max_chars` chars, ending with `…` when something was cut.
/// A `max_chars` of 0 gives an empty string. Expects cleaned input.
#[must_use]
pub fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    if max_chars == 0 {
        return String::new();
    }
    let mut out: String = s.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

/// Formats an age in milliseconds as `40s`, `2m`, `3h` or `2d` (days from 48 hours).
#[must_use]
pub fn ago(ms: u64) -> String {
    let secs = ms / 1000;
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 48 * 3600 {
        format!("{}h", secs / 3600)
    } else {
        format!("{}d", secs / 86400)
    }
}

/// Cells a cleaned string occupies, which is its char count. Expects cleaned input.
#[must_use]
pub fn width(s: &str) -> usize {
    s.chars().count()
}

#[cfg(test)]
mod tests;
