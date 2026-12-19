//! Writing a run of plain glyphs into a row, for a writer that fills every cell of a frame.
//!
//! Must not know: how a frame is drawn or written to the terminal.

use super::{Cell, Frame, GlyphCode, Rgb, Style, pack};

impl Frame {
    /// Puts each of `cells`, a glyph's code with its foreground and background, in the cells
    /// from (`col`, `row`) rightwards as a `Cell::Glyph` that is not bold, as `set` does one
    /// by one; a cell past the end of the row, or any in a row outside the frame, is left out.
    pub fn set_coded(
        &mut self,
        col: u16,
        row: u16,
        cells: impl Iterator<Item = (GlyphCode, Rgb, Rgb)>,
    ) {
        let Some(start) = self.index(col, row) else {
            return;
        };
        let words = cells.map(|(code, fg, bg)| pack::coded(code, fg, bg));
        // Asked once for the run: with no cell kept elsewhere a plain word replaces a plain
        // word, and there is nothing to count.
        if self.kept == 0 {
            let end = start + usize::from(self.cols - col);
            if let Some(slots) = self.words.get_mut(start..end) {
                for ((slot, word), i) in slots.iter_mut().zip(words).zip(start..) {
                    if *slot != word {
                        *slot = word;
                        self.damage.mark(i);
                    }
                }
            }
            return;
        }
        for (col, word) in (col..self.cols).zip(words) {
            if let Some(cell) = pack::unpack(word) {
                self.set(col, row, cell);
            }
        }
    }

    /// Puts each of `glyphs` as a `Cell::Glyph` in the cells from (`col`, `row`) rightwards,
    /// as `set` does one by one; a glyph past the end of the row, or any in a row outside the
    /// frame, is left out. While no cell is kept elsewhere a glyph that fits its word is
    /// written to it with no other check, which is what makes a frame filled cell by cell
    /// with `set` cost a third of what it cost the encoder.
    pub fn set_glyphs(&mut self, col: u16, row: u16, glyphs: impl Iterator<Item = (char, Style)>) {
        let Some(start) = self.index(col, row) else {
            return;
        };
        let room = usize::from(self.cols - col);
        for (i, (ch, style)) in glyphs.take(room).enumerate() {
            let cell = Cell::Glyph { ch, style };
            let word = pack::pack(&cell).filter(|_| self.kept == 0);
            match (word, self.words.get_mut(start + i)) {
                (Some(word), Some(slot)) => {
                    if *slot != word {
                        *slot = word;
                        self.damage.mark(start + i);
                    }
                }
                _ => {
                    // Not a plain word, or a frame that keeps cells elsewhere: `set` counts them.
                    self.set(
                        col.saturating_add(u16::try_from(i).unwrap_or(u16::MAX)),
                        row,
                        cell,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::frame::{Cell, Frame, GlyphCode, Rgb, Style, glyph_code};

    fn style(shade: u8) -> Style {
        Style {
            fg: Rgb::new(shade, 1, 2),
            bg: Rgb::new(3, shade, 4),
            bold: false,
        }
    }

    /// Glyphs of every kind a cell holds: plain, octant, and ones kept elsewhere.
    fn glyphs(n: usize) -> Vec<(char, Style)> {
        ['a', '\u{1CD05}', ' ', '雪', '\u{1CDFF}', '😀', '▌']
            .into_iter()
            .cycle()
            .zip(0u8..)
            .map(|(ch, shade)| (ch, style(shade)))
            .take(n)
            .collect()
    }

    /// What `set` gives with the same glyphs one by one.
    fn by_set(frame: &mut Frame, col: u16, row: u16, glyphs: &[(char, Style)]) {
        for (c, &(ch, style)) in (col..).zip(glyphs) {
            frame.set(c, row, Cell::Glyph { ch, style });
        }
    }

    fn filled() -> Frame {
        let mut f = Frame::new(
            9,
            4,
            Cell::Glyph {
                ch: 'x',
                style: style(9),
            },
        );
        f.put_scaled(6, 2, 'S', 2, style(7));
        f
    }

    #[test]
    fn a_run_is_what_setting_each_glyph_gives() {
        for (col, row, n) in [
            (0, 0, 9),
            (3, 1, 4),
            (0, 3, 1),
            (8, 0, 1),
            (2, 2, 3),
            (0, 1, 0),
        ] {
            let run = glyphs(n);
            let (mut a, mut b) = (
                Frame::new(9, 4, Cell::Covered),
                Frame::new(9, 4, Cell::Covered),
            );
            a.set_glyphs(col, row, run.iter().copied());
            by_set(&mut b, col, row, &run);
            assert_eq!(a, b, "{col},{row} x{n}");
            assert_eq!(a.has_kept(), b.has_kept(), "{col},{row} x{n}");
        }
    }

    #[test]
    fn a_run_over_a_frame_with_enlarged_cells_counts_them_as_set_does() {
        let run = glyphs(9);
        let (mut a, mut b) = (filled(), filled());
        a.set_glyphs(0, 2, run.iter().copied());
        by_set(&mut b, 0, 2, &run);
        assert_eq!(a, b);
        assert_eq!(a.has_enlarged(), b.has_enlarged());
        assert!(!a.has_enlarged());
    }

    #[test]
    fn a_run_stops_at_the_end_of_its_row_and_the_frame() {
        let run = glyphs(20);
        let (mut a, mut b) = (
            Frame::new(9, 4, Cell::Covered),
            Frame::new(9, 4, Cell::Covered),
        );
        a.set_glyphs(6, 1, run.iter().copied());
        by_set(&mut b, 6, 1, &run);
        assert_eq!(a, b);
        assert_eq!(a.get(0, 2), Some(Cell::Covered));
        let before = a.clone();
        a.set_glyphs(0, 4, run.iter().copied());
        a.set_glyphs(9, 0, run.iter().copied());
        assert_eq!(a, before);
    }

    #[test]
    fn plain_glyphs_after_one_kept_elsewhere_are_still_written() {
        let mut a = Frame::new(5, 1, Cell::Covered);
        a.set_glyphs(0, 0, glyphs(5).into_iter());
        let wanted = glyphs(5);
        for (c, &(ch, style)) in (0..).zip(&wanted) {
            assert_eq!(a.get(c, 0), Some(Cell::Glyph { ch, style }), "cell {c}");
        }
    }

    /// The same run by `set_coded` and by `set_glyphs` on two copies of `frame`, which must
    /// leave the same frame behind.
    fn both_ways(frame: &Frame, col: u16, row: u16, n: usize) -> Frame {
        let run: Vec<(char, Style)> = ['a', '\u{1CD05}', ' ', '\u{1CDFF}', '▌']
            .into_iter()
            .cycle()
            .zip(0u8..)
            .map(|(ch, shade)| (ch, style(shade)))
            .take(n)
            .collect();
        let (mut glyphs, mut coded) = (frame.clone(), frame.clone());
        glyphs.set_glyphs(col, row, run.iter().copied());
        let cells = run
            .iter()
            .filter_map(|&(ch, s)| glyph_code(ch).map(|code| (code, s.fg, s.bg)));
        coded.set_coded(col, row, cells);
        assert_eq!(coded, glyphs, "({col}, {row}) x {n}");
        assert_eq!(coded.kept, glyphs.kept, "({col}, {row}) x {n}");
        assert_eq!(coded.has_enlarged(), glyphs.has_enlarged());
        coded
    }

    #[test]
    fn a_coded_run_is_written_in_place_and_stops_at_the_end_of_its_row() {
        let blank = Frame::new(7, 3, Cell::Covered);
        for (col, row, n) in [(0, 0, 7), (2, 1, 3), (5, 1, 9), (6, 2, 4), (3, 2, 0)] {
            let got = both_ways(&blank, col, row, n);
            let written = got.cells().filter(|c| *c != Cell::Covered).count();
            assert_eq!(written, n.min(usize::from(7 - col)), "({col}, {row})");
        }
        let got = both_ways(&blank, 5, 1, 9);
        assert_eq!(
            got.get(6, 1),
            Some(Cell::Glyph {
                ch: '\u{1CD05}',
                style: style(1)
            })
        );
        assert_eq!(got.get(0, 2), Some(Cell::Covered));
    }

    #[test]
    fn a_coded_run_outside_the_frame_writes_nothing() {
        let blank = Frame::new(5, 2, Cell::Covered);
        for (col, row) in [(5, 0), (9, 0), (0, 2)] {
            assert_eq!(both_ways(&blank, col, row, 5), blank);
        }
    }

    #[test]
    fn a_coded_run_over_cells_kept_elsewhere_counts_them() {
        let mut held = Frame::new(9, 4, Cell::Covered);
        let snow = Cell::Glyph {
            ch: '雪',
            style: style(9),
        };
        held.set(1, 0, snow);
        held.put_scaled(3, 1, 'Z', 2, style(8));
        // Beside the kept cells, then over one of them, then over the enlarged block's origin.
        assert_eq!(both_ways(&held, 3, 0, 4).kept, 2);
        let over = both_ways(&held, 0, 0, 9);
        assert_eq!(over.kept, 1);
        let got = both_ways(&over, 0, 1, 9);
        assert_eq!(got.kept, 0);
        assert!(!got.has_enlarged());
        assert_eq!(got.elsewhere, Vec::new());
    }

    #[test]
    fn only_a_character_a_word_holds_has_a_code() {
        assert_eq!(glyph_code('雪'), None);
        assert_eq!(glyph_code('😀'), None);
        assert_eq!(glyph_code(' '), Some(GlyphCode::SPACE));
        assert_ne!(glyph_code('a'), glyph_code('b'));
        assert_ne!(glyph_code('\u{1CD00}'), glyph_code('\u{1CD01}'));
    }
}
