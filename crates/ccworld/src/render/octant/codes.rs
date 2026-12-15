//! The word code of each pattern's glyph, worked out when the program is built, so that a
//! cell is written to a frame without asking again which character its pattern draws.
//!
//! Must not know: colours, how a frame holds a cell, escape sequences.

use ccworld_term::{GlyphCode, glyph_code};

use super::tables::GLYPHS;

/// The code of `GLYPHS[p]` at index `p`, for every pattern.
pub(super) static CODES: [GlyphCode; 256] = codes();

/// [`CODES`]. A glyph with no code would be left a space, which the test of every pattern
/// rejects.
const fn codes() -> [GlyphCode; 256] {
    let mut codes = [GlyphCode::SPACE; 256];
    let mut pattern = 0;
    while pattern < codes.len() {
        if let Some(code) = glyph_code(GLYPHS[pattern]) {
            codes[pattern] = code;
        }
        pattern += 1;
    }
    codes
}

#[cfg(test)]
mod tests {
    use ccworld_term::{Cell, Frame, Rgb, Style, glyph_code};

    use super::{CODES, GLYPHS};

    #[test]
    fn every_pattern_is_written_by_its_code_as_by_its_glyph() {
        let colours = [
            (Rgb::new(0, 0, 0), Rgb::new(255, 255, 255)),
            (Rgb::new(255, 255, 255), Rgb::new(0, 0, 0)),
            (Rgb::new(1, 2, 3), Rgb::new(4, 5, 6)),
        ];
        for (fg, bg) in colours {
            let (mut coded, mut glyphs) = (
                Frame::new(16, 16, Cell::Covered),
                Frame::new(16, 16, Cell::Covered),
            );
            for (row, patterns) in (0..).zip(GLYPHS.chunks(16)) {
                let line = &CODES[usize::from(row) * 16..];
                coded.set_coded(0, row, line.iter().map(|&code| (code, fg, bg)));
                let style = Style {
                    fg,
                    bg,
                    bold: false,
                };
                glyphs.set_glyphs(0, row, patterns.iter().map(|&ch| (ch, style)));
            }
            for (i, &ch) in GLYPHS.iter().enumerate() {
                let (col, row) = (
                    u16::try_from(i % 16).unwrap(),
                    u16::try_from(i / 16).unwrap(),
                );
                assert_eq!(glyph_code(ch), Some(CODES[i]), "pattern {i}");
                assert_eq!(coded.get(col, row), glyphs.get(col, row), "pattern {i}");
                let style = Style {
                    fg,
                    bg,
                    bold: false,
                };
                assert_eq!(coded.get(col, row), Some(Cell::Glyph { ch, style }));
            }
        }
    }
}
