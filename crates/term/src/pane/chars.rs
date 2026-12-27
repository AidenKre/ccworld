//! Which characters of another window may be drawn, and how wide each is. Only a character
//! whose width in kitty is certain is let through: one drawn wider than its cells would
//! shift the rest of the row, over the box's edge.
//!
//! Must not know: escape sequences.

/// What is drawn for one character of the other window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shown {
    /// Nothing: a control character, or one that takes no cell of its own.
    Nothing,
    /// The character, one cell wide.
    One(char),
    /// The character, two cells wide.
    Two(char),
    /// A `?` over this many cells, 1 or 2: the character's width is not certain.
    Unknown(u8),
}

/// Controls, format and bidi controls, combining marks and variation selectors.
const NOTHING: &[(u32, u32)] = &[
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
    (0x2028, 0x202E),
    (0x2060, 0x206F),
    (0x20D0, 0x20FF),
    (0x302A, 0x302F),
    (0x3099, 0x309A),
    (0xFE00, 0xFE0F),
    (0xFE20, 0xFE2F),
    (0xFEFF, 0xFEFF),
    (0xE0000, 0xE0FFF),
];

/// Emoji among the symbols, which take two cells (East Asian Width `W`).
const WIDE_SYMBOLS: &[(u32, u32)] = &[
    (0x231A, 0x231B),
    (0x2329, 0x232A),
    (0x23E9, 0x23EC),
    (0x23F0, 0x23F0),
    (0x23F3, 0x23F3),
    (0x25FD, 0x25FE),
    (0x2614, 0x2615),
    (0x2630, 0x2637),
    (0x2648, 0x2653),
    (0x267F, 0x267F),
    (0x268A, 0x268F),
    (0x2693, 0x2693),
    (0x26A1, 0x26A1),
    (0x26AA, 0x26AB),
    (0x26BD, 0x26BE),
    (0x26C4, 0x26C5),
    (0x26CE, 0x26CE),
    (0x26D4, 0x26D4),
    (0x26EA, 0x26EA),
    (0x26F2, 0x26F3),
    (0x26F5, 0x26F5),
    (0x26FA, 0x26FA),
    (0x26FD, 0x26FD),
    (0x2705, 0x2705),
    (0x270A, 0x270B),
    (0x2728, 0x2728),
    (0x274C, 0x274C),
    (0x274E, 0x274E),
    (0x2753, 0x2755),
    (0x2757, 0x2757),
    (0x2795, 0x2797),
    (0x27B0, 0x27B0),
    (0x27BF, 0x27BF),
    (0x2B1B, 0x2B1C),
    (0x2B50, 0x2B50),
    (0x2B55, 0x2B55),
    (0x1F000, 0x1FAFF),
    (0x20000, 0x3FFFD),
];

/// One cell each: the Latin scripts and their neighbours, punctuation, arrows, the symbol
/// and box drawing blocks a terminal program draws with, braille spinners and the private
/// use area of patched fonts. Emoji inside these ranges are in `WIDE_SYMBOLS`, asked first.
const NARROW: &[(u32, u32)] = &[
    (0x20, 0x7E),
    (0xA0, 0x2AF),
    (0x370, 0x58F),
    (0x1E00, 0x1EFF),
    (0x2000, 0x200A),
    (0x2010, 0x2027),
    (0x202F, 0x205F),
    (0x2070, 0x209F),
    (0x20A0, 0x20CF),
    (0x2100, 0x218F),
    (0x2190, 0x2BFF),
    (0xE000, 0xF8FF),
];

/// Two cells each: CJK, kana, Hangul, full-width forms.
const WIDE: &[(u32, u32)] = &[
    (0x1100, 0x115F),
    (0x3000, 0x3029),
    (0x3030, 0x303E),
    (0x3041, 0x3096),
    (0x309B, 0x30FF),
    (0x3400, 0x4DBF),
    (0x4E00, 0x9FFF),
    (0xAC00, 0xD7A3),
    (0xF900, 0xFAFF),
    (0xFF01, 0xFF60),
    (0xFFE0, 0xFFE6),
];

fn among(table: &[(u32, u32)], c: char) -> bool {
    let n = u32::from(c);
    table.iter().any(|&(lo, hi)| (lo..=hi).contains(&n))
}

/// What to draw for `c`.
pub(super) fn shown(c: char) -> Shown {
    // Almost all of a screen is ASCII, which needs no table.
    if (' '..='~').contains(&c) {
        return Shown::One(c);
    }
    if among(NOTHING, c) {
        Shown::Nothing
    } else if among(WIDE_SYMBOLS, c) {
        Shown::Unknown(2)
    } else if among(NARROW, c) {
        Shown::One(c)
    } else if among(WIDE, c) {
        Shown::Two(c)
    } else {
        Shown::Unknown(1)
    }
}
