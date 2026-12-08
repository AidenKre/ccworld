//! The lighthouse as the one thing besides a ship that can be selected: how it is picked and
//! how the arrow keys leave it (docs/decisions/0036).
//!
//! Must not know: files, terminal bytes, what selecting the lighthouse does.

use super::{Dir, Selection, nearest};

#[cfg(test)]
mod tests;

impl Selection {
    /// Whether the lighthouse is selected.
    pub fn on_lighthouse(&self) -> bool {
        self.lamp
    }

    /// Selects the lighthouse, or if it is selected goes back to the ship that was.
    pub fn toggle_lighthouse(&mut self) {
        self.lamp = !self.lamp;
    }

    /// Selects the ship `id`.
    pub(super) fn pick(&mut self, id: &str) {
        self.id = Some(id.to_owned());
        self.lamp = false;
    }

    /// [`Selection::step_dir`] over a picture whose lighthouse is lit at `lamp`. From the
    /// lighthouse a key walks to a ship as if one stood at `lamp`. A walk never ends on it.
    pub fn walk(
        &mut self,
        dir: Dir,
        ships: &[(String, i32, i32)],
        unberthed: Option<&(String, i32, i32)>,
        lamp: (i32, i32),
    ) {
        if !self.lamp {
            self.step_dir(dir, ships, unberthed);
            return;
        }
        let mut points: Vec<(i32, i32)> = ships.iter().map(|s| (s.1, s.2)).collect();
        points.push(lamp);
        if let Some(to) = nearest(ships.len(), dir, &points) {
            self.pick(&ships[to].0);
        }
    }
}
