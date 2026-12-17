//! The repaint of the drifting snow onto a canvas that already holds it: only the flakes that
//! moved are taken off and painted again, and the pixels they touch are told to the caller.
//!
//! Must not know: cells, sessions, files, the wind.

use ccworld_term::Rgb;

use super::track::Seen;
use super::{DEPTHS, Snowfall};
use crate::world::canvas::{Canvas, Surface};

impl Snowfall {
    /// Paints and logs the whole snow after the previous log was undone. When flake positions
    /// fit in `Seen`, only moved flakes report changes, without asking the base to restore them.
    pub(crate) fn paint_sparse(
        &mut self,
        canvas: &mut Canvas,
        t_ms: u64,
        undo: &mut Vec<(i32, i32, Rgb)>,
    ) {
        if self.fits {
            self.lay::<true>(canvas, t_ms, undo);
        } else {
            self.paint_logged(canvas, t_ms, undo);
        }
    }

    /// Paints the snow at `t_ms` onto a `canvas` that holds the snow the last
    /// [`Snowfall::paint_logged`] or `repaint_logged` left, with `undo` as that left it; the
    /// result is as if the snow had been taken off and painted again. Hands `moved` each pixel
    /// of every flake that is somewhere else or fainter or stronger than it was, in its old
    /// place and its new one, and touches no other pixel, which is as it was. `false`,
    /// painting nothing, when no logged paint came before.
    pub fn repaint_logged(
        &mut self,
        canvas: &mut impl Surface,
        t_ms: u64,
        undo: &mut Vec<(i32, i32, Rgb)>,
        moved: &mut dyn FnMut(i32, i32),
    ) -> bool {
        if !self.known {
            return false;
        }
        // Taken out of `self` because `walk` borrows it whole.
        let mut marks = std::mem::take(&mut self.marks);
        marks.reset(self.size.0, self.size.1);
        self.walk(t_ms, |flake, drawn| {
            let now = Seen::of(drawn);
            if now != flake.seen {
                let rows = flake.rows();
                for (x, y) in flake.seen.pixels(rows).chain(now.pixels(rows)) {
                    marks.set(x, y);
                    moved(x, y);
                }
                flake.seen = now;
            }
        });
        // Where no flake moved, the same flakes lie over the same pixels in the same order as
        // before, so only the marked pixels are taken off and painted again.
        for &(x, y, was) in undo.iter().rev() {
            if marks.is_set(x, y) {
                canvas.set(x, y, was);
            }
        }
        undo.retain(|&(x, y, _)| !marks.is_set(x, y));
        for f in &self.flakes {
            if f.seen.alpha == 0 {
                continue;
            }
            let x = i32::from(f.seen.x);
            let colour = DEPTHS[usize::from(f.depth)].colour;
            for y in i32::from(f.seen.y)..i32::from(f.seen.y) + f.rows() {
                // The mark is tested first: reading a pixel through an `Over` costs a lookup, and
                // only the few marked pixels need it.
                if !marks.is_set(x, y) {
                    continue;
                }
                if let Some(was) = canvas.get(x, y) {
                    undo.push((x, y, was));
                    canvas.blend(x, y, colour, f.seen.alpha);
                }
            }
        }
        self.marks = marks;
        true
    }
}
