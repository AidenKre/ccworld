//! Owns the undo log for snowfall on the scene's frame, including between whole paints.
//!
//! Must not know about terminal cells or what the caller draws over the snow.

use ccworld_term::Rgb;

use super::{Base, Scene, Snow, Snowfall};
use crate::world::canvas::{Canvas, Over, Surface, Under};

impl Scene {
    /// The snow pixels as (x, y, colour before), in the order they were painted.
    pub fn flake_log(&self) -> &[(i32, i32, Rgb)] {
        &self.flaked
    }

    /// Moves the snow on `canvas`, whose last logged paint used `undo`. Updates `undo` and
    /// tells `moved` the old and new pixels of flakes that moved or changed strength. Returns
    /// `false` without painting if the snow has no logged paint to move from.
    pub fn drift_onto(
        &mut self,
        canvas: &mut impl Surface,
        t_ms: u64,
        undo: &mut Vec<(i32, i32, Rgb)>,
        moved: &mut dyn FnMut(i32, i32),
    ) -> bool {
        let painted = self
            .drifting
            .as_mut()
            .is_some_and(|snow| snow.repaint_logged(canvas, t_ms, undo, moved));
        if painted {
            // The model's positions now describe the other surface, so readers of this frame
            // must compare all its pixels the next time it is painted.
            let _seen = self.frame.take_changes();
        }
        painted
    }

    /// Moves the snow in the scene's frame and the pixels kept in `under` before later drawing.
    /// Tells `moved` each old and new pixel of a flake that moved or changed strength. The caller
    /// redraws over those kept pixels and reports the moved pixels to its reader. Returns
    /// `false` without painting if the snow has no logged paint to move from.
    pub fn drift_frame(
        &mut self,
        under: &mut Under,
        t_ms: u64,
        moved: &mut dyn FnMut(i32, i32),
    ) -> bool {
        let Some(snow) = self.drifting.as_mut() else {
            return false;
        };
        let mut drift = |frame: &mut Canvas| {
            snow.repaint_logged(&mut Over::new(frame, under), t_ms, &mut self.flaked, moved)
        };
        if matches!(self.base, Base::Runs(_)) {
            self.frame.without_tracking(drift)
        } else {
            drift(&mut self.frame)
        }
    }

    /// Takes the snow off before the next base restore using the log, in reverse paint order.
    pub(super) fn undo_flakes(&mut self) {
        if matches!(self.base, Base::Runs(_)) {
            // The rebuilt snowfall has no old flake positions to report.
            let dropped = self.drifting.is_none();
            for (col, row, was) in self.flaked.drain(..).rev() {
                if dropped {
                    self.frame.mark_changed(col, row);
                }
                self.frame.set_untracked(col, row, was);
            }
        } else {
            self.flaked.clear();
        }
    }

    /// Lays the snow over the finished world, before the caller draws anything over it.
    pub(super) fn paint_flakes(&mut self, t_ms: u64) {
        if self.snow == Snow::Off {
            return;
        }
        let snow = self
            .drifting
            .get_or_insert_with(|| Snowfall::new(&self.view, self.snow));
        if matches!(self.base, Base::Runs(_)) {
            snow.paint_sparse(&mut self.frame, t_ms, &mut self.flaked);
        } else {
            snow.paint_logged(&mut self.frame, t_ms, &mut self.flaked);
        }
    }
}
