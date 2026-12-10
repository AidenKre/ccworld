//! A palette's symbols, answered fast: the text sheets ask for a symbol per pixel.
//!
//! Must not know: where the pixels come from or how a sheet is laid out.

use std::collections::HashMap;

use super::Rgb;
use super::sheets::Palette;

/// A palette's symbols with every answer remembered: `Palette::symbol` scans the palette, and a
/// sheet asks about every pixel.
pub(super) struct Lookup<'a> {
    /// The palette answering.
    palette: &'a Palette,
    /// Colours already answered.
    seen: HashMap<Rgb, char>,
    /// The latest answer, because neighbouring pixels are mostly equal.
    last: Option<(Rgb, char)>,
}

impl<'a> Lookup<'a> {
    /// A lookup over `palette`, with nothing remembered yet.
    pub(super) fn new(palette: &'a Palette) -> Self {
        Self {
            palette,
            seen: HashMap::new(),
            last: None,
        }
    }

    /// The same symbol as `Palette::symbol`.
    pub(super) fn symbol(&mut self, colour: Rgb) -> char {
        if let Some((c, s)) = self.last
            && c == colour
        {
            return s;
        }
        let palette = self.palette;
        let s = *self
            .seen
            .entry(colour)
            .or_insert_with(|| palette.symbol(colour));
        self.last = Some((colour, s));
        s
    }

    /// The symbols of `row`, as text.
    pub(super) fn text(&mut self, row: &[Rgb]) -> String {
        row.iter().map(|p| self.symbol(*p)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Lookup, Palette, Rgb};
    use crate::gallery::RgbFrame;
    use crate::gallery::sheets::Crop;

    #[test]
    fn answers_match_the_palette_for_listed_and_dropped_colours_in_any_order() {
        let px: Vec<Rgb> = (0..=99)
            .map(|i| Rgb::new(i % 10 * 25, i / 10 * 25, 0))
            .collect();
        let f = RgbFrame {
            width: 10,
            height: 10,
            px: px.clone(),
        };
        let whole = Crop {
            x0: 0,
            y0: 0,
            x1: 10,
            y1: 10,
        };
        let palette = Palette::build(&[&f], whole, Rgb::new(0, 0, 0));
        assert!(palette.merged);
        let mut lookup = Lookup::new(&palette);
        // Twice over and then reversed: remembered answers must not change.
        for c in px.iter().chain(&px).chain(px.iter().rev()) {
            assert_eq!(lookup.symbol(*c), palette.symbol(*c), "{c:?}");
        }
    }

    #[test]
    fn a_row_becomes_one_symbol_per_pixel() {
        let (a, b) = (Rgb::new(0, 0, 0), Rgb::new(255, 255, 255));
        let f = RgbFrame {
            width: 3,
            height: 1,
            px: vec![a, b, a],
        };
        let whole = Crop {
            x0: 0,
            y0: 0,
            x1: 3,
            y1: 1,
        };
        let palette = Palette::build(&[&f], whole, a);
        let mut lookup = Lookup::new(&palette);
        let (sa, sb) = (palette.symbol(a), palette.symbol(b));
        assert_ne!(sa, sb);
        assert_eq!(lookup.text(&f.px), format!("{sa}{sb}{sa}"));
        assert_eq!(lookup.text(&[]), "");
    }
}
