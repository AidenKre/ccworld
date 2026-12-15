//! What a person sees in a cell of a screen, so that two screens are judged by their pixels
//! and chars and not by which of two equal drawings wrote them (docs/decisions/0152).
//!
//! Must not know: who drew the screens.

use std::collections::HashMap;

use ccworld_term::testutil::{Screen, Shown};
use ccworld_term::{Rgb, Style};

use crate::render::octant::octant_char;

/// What one cell looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Look {
    /// Cleared and never written.
    Blank,
    /// The 8 pixels of a space or an octant glyph.
    Pixels([Rgb; 8]),
    /// Any other char, its style and the cell it was written at.
    Text(char, Style, usize),
}

/// Which pixels the foreground of each glyph of the picture draws.
pub(super) struct Eye(HashMap<char, u8>);

impl Eye {
    pub(super) fn new() -> Eye {
        let mut masks = HashMap::new();
        for pattern in 0..=u8::MAX {
            let (ch, swapped) = octant_char(pattern);
            let mask = if swapped { !pattern } else { pattern };
            let other = masks.insert(ch, mask);
            assert!(other.is_none_or(|m| m == mask), "{ch:?} draws two patterns");
        }
        assert_eq!(masks.get(&' '), Some(&0), "a space draws its background");
        Eye(masks)
    }

    pub(super) fn look(&self, cell: Shown) -> Look {
        let Some((ch, style, at)) = cell else {
            return Look::Blank;
        };
        match self.0.get(&ch) {
            Some(&mask) => Look::Pixels(std::array::from_fn(|i| {
                if mask >> i & 1 == 1 {
                    style.fg
                } else {
                    style.bg
                }
            })),
            None => Look::Text(ch, style, at),
        }
    }

    /// Fails, saying `step`, unless `screen`, `cols` wide, looks as `want` does.
    pub(super) fn assert_same(&self, screen: &Screen, want: &Screen, cols: u16, step: &str) {
        assert_eq!(screen.cells().len(), want.cells().len(), "{step}: size");
        let mut off = screen
            .cells()
            .iter()
            .zip(want.cells())
            .enumerate()
            .map(|(at, (&got, &want))| (at, self.look(got), self.look(want)))
            .filter(|(_, got, want)| got != want);
        if let Some((at, got, want)) = off.next() {
            let cols = usize::from(cols);
            let (col, row) = (at % cols, at / cols);
            let more = off.count();
            panic!(
                "{step}: cell {col},{row} and {more} more differ from a compose from scratch: \
                 {got:?} instead of {want:?}"
            );
        }
    }
}

#[test]
fn the_two_ways_to_draw_a_split_look_the_same_and_other_pixels_do_not() {
    let eye = Eye::new();
    let (red, blue) = (Rgb::new(200, 0, 0), Rgb::new(0, 0, 200));
    let cell = |ch, fg, bg| {
        let style = Style {
            fg,
            bg,
            bold: false,
        };
        eye.look(Some((ch, style, 0)))
    };
    for pattern in 0..=u8::MAX {
        let (ch, swapped) = octant_char(pattern);
        let (fg, bg) = if swapped { (blue, red) } else { (red, blue) };
        let want: [Rgb; 8] =
            std::array::from_fn(|i| if pattern >> i & 1 == 1 { red } else { blue });
        assert_eq!(cell(ch, fg, bg), Look::Pixels(want), "{pattern}");
    }
    assert_eq!(cell(' ', red, blue), cell(' ', blue, blue));
    assert_ne!(cell(' ', red, blue), cell(' ', red, red));
    assert_ne!(cell('a', red, blue), cell('a', blue, blue));
    assert_eq!(eye.look(None), Look::Blank);
}
