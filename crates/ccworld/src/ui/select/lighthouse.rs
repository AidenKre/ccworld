//! The lighthouse as the one thing besides a ship that can be selected: how it is picked
//! (docs/decisions/0064, 0086), how a walk key leaves it for the ship that way
//! (docs/decisions/0095), and Tab's stop on it for the keeper (docs/decisions/0043).
//!
//! Must not know: files, terminal bytes, what selecting the lighthouse does.

use super::grid::nearest;
use super::{Dir, Selection};
use crate::model::types::{Activity, FleetView};

#[cfg(test)]
mod tests;

/// Where Tab stops, in visiting order as [`super::attention_queue`] orders ships: an index into
/// `view.ships`, or `None` for the lighthouse while the keeper's session needs attention.
pub(crate) fn stops(view: &FleetView) -> Vec<Option<usize>> {
    let ships = view.ships.iter().enumerate().map(|(i, s)| (Some(i), s));
    let keeper = view.keeper.iter().map(|s| (None, s));
    let mut keyed: Vec<(u8, u64, Option<usize>)> = ships
        .chain(keeper)
        .filter_map(|(at, s)| match s.activity {
            Activity::Blocked { since_ms, .. } => Some((0, since_ms, at)),
            Activity::Error { since_ms, .. } => Some((1, since_ms, at)),
            Activity::Done { since_ms }
            | Activity::Background {
                since_ms,
                agents: 0,
                seen: false,
                ..
            } => Some((2, since_ms, at)),
            Activity::CutOff { since_ms } => Some((3, since_ms, at)),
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
    }

    /// Selects the ship `id`.
    pub(super) fn pick(&mut self, id: &str) {
        self.id = Some(id.to_owned());
        self.lamp = false;
    }

    /// One walk key over `ships`. From a selected lighthouse the key goes from `lamp`, the spot
    /// the lighthouse is drawn at, as it would from a ship drawn there. No key ever ends on the
    /// lighthouse while there is a ship and a lamp.
    pub(super) fn step_grid(
        &mut self,
        dir: Dir,
        ships: &[(String, i32, i32)],
        unberthed: Option<&(String, i32, i32)>,
        lamp: Option<(i32, i32)>,
    ) {
        // With no ship to go to the lighthouse stays selected.
        if ships.is_empty() {
            return;
        }
        let mut points: Vec<(i32, i32)> = ships.iter().map(|s| (s.1, s.2)).collect();
        let from = if self.lamp {
            let Some(lamp) = lamp else {
                return;
            };
            points.push(lamp);
            points.len() - 1
        } else {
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
            from
        };
        if let Some(to) = nearest(from, dir, &points) {
            self.pick(&ships[to].0);
        }
    }
}
