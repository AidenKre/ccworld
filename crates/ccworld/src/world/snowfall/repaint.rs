//! The repaint of the drifting snow onto a canvas that already holds it: only the flakes that
//! moved are taken off and painted again, and the pixels they touch are told to the caller.
//!
//! Must not know: cells, sessions, files, the wind.

use ccworld_term::Rgb;

use super::track::{Marks, Seen};
use super::{DEPTHS, Snowfall};
use crate::world::canvas::Surface;

impl Snowfall {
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
        let mut marks = Marks::new(self.size.0, self.size.1);
        self.walk(t_ms, |flake, drawn| {
            let now = Seen::of(drawn);
            if now != flake.seen {
                let rows = flake.rows();
                for seen in [flake.seen, now].into_iter().filter(|s| s.alpha > 0) {
                    for y in i32::from(seen.y)..i32::from(seen.y) + rows {
                        marks.set(i32::from(seen.x), y);
                        moved(i32::from(seen.x), y);
                    }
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
                if let Some(was) = canvas.get(x, y).filter(|_| marks.is_set(x, y)) {
                    undo.push((x, y, was));
                    canvas.blend(x, y, colour, f.seen.alpha);
                }
            }
        }
        true
    }
}
