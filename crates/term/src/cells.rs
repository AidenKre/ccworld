//! Quadrants for terminals that leave octants to a font that lacks them: each octant or
//! quarter-height block becomes the nearest of the sixteen quadrant and half blocks, in the
//! characters and in bytes ready to be written (docs/decisions/0211).
//!
//! Must not know: frames, colours, sessions.

/// The first octant code point; the 230 octants follow it in the order of their patterns.
const FIRST: u32 = 0x1CD00;

/// The patterns of a 2 x 4 cell that Unicode drew with older characters, and so gave no octant
/// code point. Bit i of a pattern is pixel i, left to right then top to bottom.
const NOT_OCTANTS: [u8; 26] = [
    0, 1, 2, 3, 5, 10, 15, 20, 40, 63, 64, 80, 85, 90, 95, 128, 160, 165, 170, 175, 192, 240, 245,
    250, 252, 255,
];

/// The glyph for each set of quadrants: bit 0 top left, 1 top right, 2 bottom left, 3 bottom
/// right.
const QUADRANTS: [char; 16] = [
    ' ', '▘', '▝', '▀', '▖', '▌', '▞', '▛', '▗', '▚', '▐', '▜', '▄', '▙', '▟', '█',
];

/// The pattern of each octant, from `FIRST` on.
const PATTERNS: [u8; 230] = patterns();

const fn patterns() -> [u8; 230] {
    let mut all = [0; 230];
    let (mut pattern, mut next, mut skip) = (0u8, 0, 0);
    while next < all.len() {
        if skip < NOT_OCTANTS.len() && NOT_OCTANTS[skip] == pattern {
            skip += 1;
        } else {
            all[next] = pattern;
            next += 1;
        }
        pattern = pattern.wrapping_add(1);
    }
    all
}

/// The quadrants nearest `pattern`. A quadrant is two pixels, one above the other: both lit
/// lights it, neither leaves it. With one of them lit it takes the cell's smaller side, so that
/// a thin line stays; with half the cell lit, the upper pixel says.
fn quadrants(pattern: u8) -> char {
    let lit = pattern.count_ones();
    let mut set = 0;
    for (quadrant, upper) in [0, 1, 4, 5].into_iter().enumerate() {
        let (top, bottom) = (pattern >> upper & 1, pattern >> (upper + 2) & 1);
        let on = match top + bottom {
            0 => false,
            2 => true,
            _ => lit < 4 || (lit == 4 && top == 1),
        };
        set |= usize::from(on) << quadrant;
    }
    QUADRANTS[set]
}

/// `ch` as a terminal without octants is to be sent it: an octant, `▂` or `▆` becomes its
/// nearest quadrant glyph, and every other character stays as it is.
#[must_use]
pub fn without_octants(ch: char) -> char {
    match ch {
        '▂' => quadrants(0b1100_0000),
        '▆' => quadrants(0b1111_1100),
        _ => (ch as u32)
            .checked_sub(FIRST)
            .and_then(|at| PATTERNS.get(at as usize))
            .map_or(ch, |&pattern| quadrants(pattern)),
    }
}

/// [`without_octants`] of every character in `bytes`, UTF-8 text with escape sequences, in
/// place. Every replacement is no longer than what it replaces.
pub(crate) fn rewrite(bytes: &mut Vec<u8>) {
    let (mut read, mut write) = (0, 0);
    while read < bytes.len() {
        // The lead bytes of `▂` and `▆` (U+2582, U+2586) and of U+1CD00 to U+1CDFF.
        let len = match bytes[read..] {
            [0xE2, 0x96, 0x82 | 0x86, ..] => 3,
            [0xF0, 0x9C, 0xB4..=0xB7, _, ..] => 4,
            _ => 0,
        };
        let found = std::str::from_utf8(&bytes[read..read + len])
            .ok()
            .and_then(|text| text.chars().next());
        if let Some(ch) = found {
            let mut utf8 = [0; 4];
            let new = without_octants(ch).encode_utf8(&mut utf8).as_bytes();
            bytes[write..write + new.len()].copy_from_slice(new);
            read += len;
            write += new.len();
        } else {
            bytes[write] = bytes[read];
            read += 1;
            write += 1;
        }
    }
    bytes.truncate(write);
}

#[cfg(test)]
mod tests {
    use super::{QUADRANTS, quadrants, rewrite, without_octants};

    #[test]
    fn a_pattern_of_whole_quadrants_is_drawn_exactly() {
        for (set, glyph) in QUADRANTS.into_iter().enumerate() {
            let pattern = [0b0000_0101, 0b0000_1010, 0b0101_0000, 0b1010_0000]
                .into_iter()
                .enumerate()
                .filter(|(q, _)| set >> q & 1 == 1)
                .fold(0, |all, (_, bits)| all | bits);
            assert_eq!(quadrants(pattern), glyph, "{pattern:08b}");
        }
    }

    #[test]
    fn a_thin_line_stays_and_a_thin_gap_stays() {
        assert_eq!(quadrants(0b0000_0011), '▀');
        assert_eq!(quadrants(0b1100_0000), '▄');
        assert_eq!(quadrants(0b1111_1100), '▄');
        assert_eq!(quadrants(0b0011_1111), '▀');
    }

    #[test]
    fn a_cell_half_lit_in_stripes_goes_by_its_upper_pixels() {
        assert_eq!(quadrants(0b0011_0011), '█');
        assert_eq!(quadrants(0b1100_1100), ' ');
    }

    #[test]
    fn only_octants_and_quarter_blocks_are_replaced() {
        // U+1CD00 is pattern 4: one pixel, in the top left quadrant.
        assert_eq!(without_octants('\u{1CD00}'), '▘');
        // U+1CDE5, the last, is pattern 254: all but the first pixel.
        assert_eq!(without_octants('\u{1CDE5}'), '▟');
        assert_eq!(without_octants('▂'), '▄');
        assert_eq!(without_octants('▆'), '▄');
        for ch in ['a', '▌', '─', '╭', '·', '\u{1CDE6}', '\u{1CCFF}', '雪'] {
            assert_eq!(without_octants(ch), ch);
        }
    }

    #[test]
    fn bytes_are_rewritten_in_place_around_escape_sequences() {
        let mut bytes = "\x1b[1;1H\u{1CD00}a▂雪─\x1b[0m\u{1CDE5}"
            .as_bytes()
            .to_vec();
        rewrite(&mut bytes);
        assert_eq!(bytes, "\x1b[1;1H▘a▄雪─\x1b[0m▟".as_bytes());
    }
}
