//! A cell as one 64-bit word.
//!
//! Bits 0 to 23 are the background, 24 to 47 the foreground, bit 48 is bold and bits 49 to 63
//! a 15-bit code that says which character it is, or that the cell is not in the word. Codes
//! up to `OCTANTS - 1` are the character itself, the next 256 the octant block from U+1CD00,
//! and the top two stand for `Covered` and for a cell kept elsewhere (an enlarged character,
//! or one outside the two ranges: its index in the low 48 bits). Two words of cells in the
//! word are equal exactly when the cells are.
//!
//! Must not know: frames, escape sequences.

use crate::frame::{Cell, Rgb, Style};

/// The first code past the characters that stand for themselves: every one below U+6000.
const OCTANTS: u64 = 0x6000;

/// `OCTANTS` as a `u32`.
const OCTANT_CODE: u32 = 0x6000;

/// The first octant block code point, U+1CD00, which code `OCTANTS` stands for.
const OCTANT_START: u32 = 0x1CD00;

/// The code point just past the octant block's range.
const OCTANT_END: u32 = OCTANT_START + 0x100;

/// Where the code starts in a word.
const CODE_SHIFT: u32 = 49;

/// The code of a cell that is kept elsewhere.
const ELSEWHERE: u64 = 0x7FFE;

/// The word of a `Covered` cell: the top code, with the colours and weight clear.
pub(super) const COVERED: u64 = 0x7FFF << CODE_SHIFT;

const BOLD: u64 = 1 << 48;

/// A character as the code bits of a cell's word, for a writer that draws the same characters
/// frame after frame and looks each one's code up once. Opaque: the layout of a word stays
/// here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlyphCode(u64);

impl GlyphCode {
    /// The code of a space, for filling a table of codes before its entries are known.
    pub const SPACE: GlyphCode = GlyphCode((' ' as u64) << CODE_SHIFT);
}

/// The code of `ch`, or `None` for a character no word holds, whose cells are kept elsewhere.
/// `const`, so that a table of codes is read-only data.
#[inline]
pub const fn glyph_code(ch: char) -> Option<GlyphCode> {
    let code = match ch as u32 {
        c if (c as u64) < OCTANTS => c as u64,
        c @ OCTANT_START..OCTANT_END => OCTANTS + (c - OCTANT_START) as u64,
        _ => return None,
    };
    Some(GlyphCode(code << CODE_SHIFT))
}

/// The word of a glyph of `code` that is not bold.
#[inline]
pub(super) fn coded(code: GlyphCode, fg: Rgb, bg: Rgb) -> u64 {
    code.0 | colours(fg, bg)
}

/// The word for `cell`, or `None` when it has to be kept elsewhere.
#[inline]
pub(super) fn pack(cell: &Cell) -> Option<u64> {
    match *cell {
        Cell::Glyph { ch, style } => {
            let word = coded(glyph_code(ch)?, style.fg, style.bg);
            Some(word | (u64::from(style.bold) * BOLD))
        }
        Cell::Scaled { .. } => None,
        Cell::Covered => Some(COVERED),
    }
}

/// The cell `word` holds, or `None` when it points at one kept elsewhere.
pub(super) fn unpack(word: u64) -> Option<Cell> {
    let code = word >> CODE_SHIFT;
    if code == ELSEWHERE {
        return None;
    }
    if word == COVERED {
        return Some(Cell::Covered);
    }
    let point = match u32::try_from(code) {
        Ok(c) if code < OCTANTS => c,
        Ok(c) => OCTANT_START + (c - OCTANT_CODE),
        Err(_) => 0,
    };
    let ch = char::from_u32(point).unwrap_or(char::REPLACEMENT_CHARACTER);
    let part = |shift: u32| u8::try_from(word >> shift & 0xFF).unwrap_or(0);
    let rgb = |at: u32| Rgb::new(part(at + 16), part(at + 8), part(at));
    let style = Style {
        fg: rgb(24),
        bg: rgb(0),
        bold: word & BOLD != 0,
    };
    Some(Cell::Glyph { ch, style })
}

/// The word that points at entry `index` of the cells kept elsewhere.
pub(super) fn elsewhere(index: usize) -> u64 {
    ELSEWHERE << CODE_SHIFT | index as u64
}

/// The entry `word` points at; meaningful only when `is_elsewhere(word)`.
pub(super) fn index_of(word: u64) -> usize {
    usize::try_from(word & (BOLD - 1)).unwrap_or(usize::MAX)
}

/// Whether `word` points at a cell kept elsewhere.
pub(super) fn is_elsewhere(word: u64) -> bool {
    word >> CODE_SHIFT == ELSEWHERE
}

fn colours(fg: Rgb, bg: Rgb) -> u64 {
    let rgb = |c: Rgb| u64::from(c.r) << 16 | u64::from(c.g) << 8 | u64::from(c.b);
    rgb(fg) << 24 | rgb(bg)
}

#[cfg(test)]
mod tests {
    use super::{COVERED, elsewhere, index_of, is_elsewhere, pack, unpack};
    use crate::frame::{Cell, Rgb, Style};
    use std::collections::HashSet;

    fn style(r: u8, g: u8, b: u8, bold: bool) -> Style {
        Style {
            fg: Rgb::new(r, g, b),
            bg: Rgb::new(b, r, g),
            bold,
        }
    }

    /// Characters on both sides of each edge of the two ranges that stand for themselves.
    const EDGES: [char; 12] = [
        '\0',
        'a',
        '\u{5FFF}',
        '\u{6000}',
        '\u{FFFF}',
        '\u{1CCFF}',
        '\u{1CD00}',
        '\u{1CD01}',
        '\u{1CDFF}',
        '\u{1CE00}',
        '\u{1FB00}',
        '\u{10FFFF}',
    ];

    #[test]
    fn a_glyph_in_a_range_comes_back_whole_and_the_others_are_kept_elsewhere() {
        let kept = [
            '\u{6000}',
            '\u{FFFF}',
            '\u{1CCFF}',
            '\u{1CE00}',
            '\u{1FB00}',
            '\u{10FFFF}',
        ];
        for ch in EDGES {
            for bold in [false, true] {
                let cell = Cell::Glyph {
                    ch,
                    style: style(255, 0, 7, bold),
                };
                match pack(&cell) {
                    Some(word) => {
                        assert!(!kept.contains(&ch), "{ch:?}");
                        assert_eq!(unpack(word), Some(cell));
                        assert!(!is_elsewhere(word));
                    }
                    None => assert!(kept.contains(&ch), "{ch:?}"),
                }
            }
        }
    }

    #[test]
    fn covered_comes_back_and_scaled_is_never_in_a_word() {
        assert_eq!(pack(&Cell::Covered), Some(COVERED));
        assert_eq!(unpack(COVERED), Some(Cell::Covered));
        for scale in [0, 1, 7, 255] {
            let cell = Cell::Scaled {
                ch: 'a',
                scale,
                style: style(1, 2, 3, false),
            };
            assert_eq!(pack(&cell), None);
        }
    }

    #[test]
    fn every_component_of_the_style_has_its_own_bits() {
        let mut words = HashSet::new();
        for ch in ['a', 'b', '\u{1CD00}', '\u{1CDE5}'] {
            for bold in [false, true] {
                for v in [0, 1, 128, 255] {
                    for at in 0..6 {
                        let mut c = [3u8; 6];
                        c[at] = v;
                        let style = Style {
                            fg: Rgb::new(c[0], c[1], c[2]),
                            bg: Rgb::new(c[3], c[4], c[5]),
                            bold,
                        };
                        let cell = Cell::Glyph { ch, style };
                        let word = pack(&cell).unwrap();
                        assert_eq!(unpack(word), Some(cell));
                        words.insert(word);
                    }
                }
            }
        }
        // 4 chars x 2 weights x 4 values x 6 places, none alike.
        assert_eq!(words.len(), 4 * 2 * 4 * 6);
        assert!(!words.contains(&COVERED));
    }

    #[test]
    fn a_pointer_keeps_its_index_and_is_told_from_a_cell() {
        for index in [0, 1, 4095, (1 << 48) - 1] {
            let word = elsewhere(index);
            assert!(is_elsewhere(word));
            assert_eq!(index_of(word), index);
            assert_eq!(unpack(word), None);
        }
        assert!(!is_elsewhere(COVERED));
    }
}
