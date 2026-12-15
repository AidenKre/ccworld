//! Blending a whole row of pixels: the run is clipped to the canvas and noted as written
//! once, not once for each of its pixels.
//!
//! Must not know: sessions, files, cells.

use ccworld_term::Rgb;

use super::{Alpha, Canvas, mix};

impl Canvas {
    /// Blends the pixels `x0..=x1` of row `y`, clipped to the canvas.
    pub fn hline(&mut self, x0: i32, x1: i32, y: i32, c: Rgb, a: Alpha) {
        let (x0, x1) = (x0.max(0), x1.min(self.w - 1));
        // An empty run must not be noted: `touch_span` can mark a block for one.
        if x0 > x1 {
            return;
        }
        // `None` for a row off the canvas, which is not noted either.
        let Some(first) = self.index(x0, y) else {
            return;
        };
        let len = usize::try_from(x1 - x0 + 1).unwrap_or(0);
        let Some(row) = self.px.get_mut(first..first + len) else {
            return;
        };
        match self.track.as_mut() {
            Some(track) => track.touch_span(y, x0, x1 + 1),
            None => self.stamp = 0,
        }
        for p in row {
            *p = mix(*p, c, a);
        }
    }
}
