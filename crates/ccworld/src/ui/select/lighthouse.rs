//! The lighthouse as the one thing besides a ship that can be selected: how it is picked, how
//! the walk keys cross it (docs/decisions/0036, 0041), and Tab's stop on it for the keeper
//! (docs/decisions/0043).
//!
//! Must not know: files, terminal bytes, what selecting the lighthouse does.

use super::{Dir, Selection, nearest};
use crate::model::types::{Activity, FleetView};

#[cfg(test)]
mod tests;

/// Where Tab stops, in visiting order as [`super::attention_queue`] orders ships: an index into
/// `view.ships`, or `None` for the lighthouse while the keeper's session needs attention.
pub(super) fn stops(view: &FleetView) -> Vec<Option<usize>> {
    let ships = view.ships.iter().enumerate().map(|(i, s)| (Some(i), s));
    let keeper = view.keeper.iter().map(|s| (None, s));
    let mut keyed: Vec<(u8, u64, Option<usize>)> = ships
        .chain(keeper)
        .filter_map(|(at, s)| match s.activity {
            Activity::Blocked { since_ms, .. } => Some((0, since_ms, at)),
            Activity::Error { since_ms, .. } => Some((1, since_ms, at)),
            Activity::Done { since_ms } => Some((2, since_ms, at)),
            _ => None,
        })
        .collect();
    keyed.sort_unstable();
    keyed.into_iter().map(|(_, _, at)| at).collect()
}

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

    /// [`Selection::step_dir`] over a picture whose lighthouse is the cell at `lamp`. With two
    /// ships or more a key can end on it; with one or none no key leaves a ship for it.
    pub fn walk(
        &mut self,
        dir: Dir,
        ships: &[(String, i32, i32)],
        unberthed: Option<&(String, i32, i32)>,
        lamp: (i32, i32),
    ) {
        self.step_grid(dir, ships, unberthed, Some(lamp));
    }

    /// One walk key over `ships`, with the lighthouse's cell if the picture has one.
    pub(super) fn step_grid(
        &mut self,
        dir: Dir,
        ships: &[(String, i32, i32)],
        unberthed: Option<&(String, i32, i32)>,
        lamp: Option<(i32, i32)>,
    ) {
        let mut points: Vec<(i32, i32)> = ships.iter().map(|s| (s.1, s.2)).collect();
        let lamp = lamp.filter(|_| self.lamp || ships.len() >= 2);
        points.extend(lamp);
        let lamp_at = lamp.map(|_| ships.len());
        let from = if self.lamp {
            lamp_at
        } else {
            let ghost = unberthed.filter(|u| Some(u.0.as_str()) == self.get());
            let held = ships.iter().position(|s| Some(s.0.as_str()) == self.get());
            held.or_else(|| {
                ghost.map(|u| {
                    points.push((u.1, u.2));
                    points.len() - 1
                })
            })
        };
        let Some(from) = from else {
            if let Some(first) = ships.first() {
                self.pick(&first.0);
            }
            return;
        };
        match nearest(from, dir, &points) {
            Some(to) if Some(to) == lamp_at => self.lamp = true,
            Some(to) => self.pick(&ships[to].0),
            None => {}
        }
    }
}
