//! The lighthouse as the one thing besides a ship that can be selected: how it is picked
//! (docs/decisions/0064, 0086), how a walk key leaves it for the ship that was selected, and Tab's
//! stop on it for the keeper (docs/decisions/0043).
//!
//! Must not know: files, terminal bytes, what selecting the lighthouse does.

use super::grid::{lies, nearest};
use super::{Dir, Selection};
use crate::model::types::{Activity, FleetView};

#[cfg(test)]
mod tests;

/// The most steps a run of walk keys remembers, so that a held key cannot grow it without end.
const RUN_KEPT: usize = 32;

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

    /// Selects the lighthouse, or if it is selected goes back to the ship that was: what `L`
    /// does.
    pub fn toggle_lighthouse(&mut self) {
        self.lamp = !self.lamp;
        self.trail.clear();
    }

    /// Ends the run of walk keys, so the next one moves on instead of going back: what any key
    /// but a walk key does.
    pub fn forget_run(&mut self) {
        self.trail.clear();
    }

    /// Selects the ship `id`.
    pub(super) fn pick(&mut self, id: &str) {
        self.id = Some(id.to_owned());
        self.lamp = false;
        self.trail.clear();
    }

    /// One walk key over `ships`. From a selected lighthouse the key only goes back to the ship
    /// that was selected, or picks the first ship when that one has gone; the next key moves
    /// on. No key ever ends on the lighthouse while there is a ship.
    pub(super) fn step_grid(
        &mut self,
        dir: Dir,
        ships: &[(String, i32, i32)],
        unberthed: Option<&(String, i32, i32)>,
    ) {
        // With no ship to go to the lighthouse stays selected.
        if ships.is_empty() {
            return;
        }
        let from_lamp = self.lamp;
        self.lamp = false;
        let mut points: Vec<(i32, i32)> = ships.iter().map(|s| (s.1, s.2)).collect();
        let ghost = unberthed.filter(|u| Some(u.0.as_str()) == self.get());
        let held = ships.iter().position(|s| Some(s.0.as_str()) == self.get());
        let from = held.or_else(|| {
            ghost.map(|u| {
                points.push((u.1, u.2));
                points.len() - 1
            })
        });
        let Some(from) = from else {
            if let Some(first) = ships.first() {
                self.pick(&first.0);
            }
            return;
        };
        // The owner's rule (docs/decisions/0064): leaving the lighthouse is a step of its own.
        // Toggling the lighthouse ended the run, so there is none to go back along.
        if from_lamp {
            return;
        }
        if let Some((left, came, round)) = self.trail.last()
            && *came == dir.opposite()
        {
            // A resize or a ship that changed state can put the ship left anywhere. A step
            // that came round is against its way back from the start, so it is undone only
            // while the same key would still make it.
            let back = ships.iter().position(|s| s.0 == *left).is_some_and(|l| {
                lies(points[from], points[l], dir)
                    || *round && nearest(l, *came, &points) == Some(from)
            });
            if back {
                self.id = self.trail.pop().map(|step| step.0);
                return;
            }
            self.trail.clear();
        }
        if let Some(to) = nearest(from, dir, &points) {
            let round = !lies(points[from], points[to], dir);
            let mut trail = std::mem::take(&mut self.trail);
            trail.extend(self.id.clone().map(|id| (id, dir, round)));
            trail.drain(..trail.len().saturating_sub(RUN_KEPT));
            self.pick(&ships[to].0);
            self.trail = trail;
        }
    }
}
