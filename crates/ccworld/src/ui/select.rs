//! Selection: which ship is picked and how keys move the pick.
//!
//! Must not know: files, terminal bytes.

use crate::model::types::{FleetView, Session};

mod grid;
mod lighthouse;

pub use grid::nearest;
pub(crate) use lighthouse::stops;

/// A direction of travel on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    /// Towards smaller x.
    Left,
    /// Towards larger y (screen y grows downward).
    Down,
    /// Towards smaller y.
    Up,
    /// Towards larger x.
    Right,
}

impl Dir {
    /// One step this way on the picture, as (x, y).
    fn unit(self) -> (i64, i64) {
        match self {
            Dir::Left => (-1, 0),
            Dir::Down => (0, 1),
            Dir::Up => (0, -1),
            Dir::Right => (1, 0),
        }
    }
}

/// Indices into `view.ships` of the ships needing attention, in visiting order: blocked, then
/// errored, then done, then cut off, each longest waiting first. Limited ships are not attention
/// cases.
pub fn attention_queue(view: &FleetView) -> Vec<usize> {
    stops(view).into_iter().flatten().collect()
}

/// What is selected: a ship, kept by session id so it survives reordering, or the lighthouse.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// Session id of the selected ship.
    id: Option<String>,
    /// The lighthouse is selected instead; `id` keeps the ship to go back to.
    lamp: bool,
}

impl Selection {
    /// The selected session id; `None` while the lighthouse is selected.
    pub fn get(&self) -> Option<&str> {
        self.id.as_deref().filter(|_| !self.lamp)
    }

    /// Keeps the lighthouse, or the ship if it is still there; else picks the head of the
    /// attention queue, else the first ship, else nothing.
    pub fn ensure(&mut self, view: &FleetView) {
        if self.lamp {
            return;
        }
        if let Some(id) = &self.id
            && view.ships.iter().any(|s| &s.id == id)
        {
            return;
        }
        let pick = attention_queue(view)
            .first()
            .copied()
            .or(if view.ships.is_empty() { None } else { Some(0) });
        self.id = pick.map(|i| view.ships[i].id.clone());
    }

    /// Follows a session whose process took the new id `to` in place of `from`.
    pub fn follow(&mut self, from: &str, to: &str) {
        if self.id.as_deref() == Some(from) {
            self.id = Some(to.to_owned());
        }
    }

    /// Moves to the ship `dir` points at (`grid::nearest`), judged only from where the ships
    /// are drawn now, whatever was pressed before; `ships` holds (id, x, y) of each ship where
    /// it is drawn, in picture pixels. A selected ship that is not among them is `unberthed`,
    /// with the spot it is taken to stand on: the walk starts there. The lighthouse is no stop
    /// of the walk: a key on a selected one goes to the ship `dir` points at from `lamp`, and
    /// does nothing while the picture has no lamp.
    pub fn step_dir(
        &mut self,
        dir: Dir,
        ships: &[(String, i32, i32)],
        unberthed: Option<&(String, i32, i32)>,
        lamp: Option<(i32, i32)>,
    ) {
        self.step_grid(dir, ships, unberthed, lamp);
    }

    /// Moves along the attention queue, wrapping; from outside it, enters at the head (forward)
    /// or the tail (back). A keeper that needs attention is in the queue as the lighthouse.
    /// After the ones that need attention come the other ships the cap hides, in the order of
    /// `view.ships`.
    pub fn step_queue(&mut self, forward: bool, view: &FleetView) {
        let mut queue = stops(view);
        let quiet = |(i, s): (usize, &Session)| {
            (view.hidden.contains(&s.id) && !queue.contains(&Some(i))).then_some(Some(i))
        };
        let hidden: Vec<_> = view.ships.iter().enumerate().filter_map(quiet).collect();
        queue.extend(hidden);
        self.step(forward, view, &queue);
    }

    /// Moves to the next one that needs attention, in the order of [`Selection::step_queue`].
    /// False, with nothing moved, when nobody does.
    pub fn step_waiting(&mut self, view: &FleetView) -> bool {
        self.step(true, view, &stops(view))
    }

    /// Moves along `queue`, as [`stops`] names its entries. False when it is empty.
    fn step(&mut self, forward: bool, view: &FleetView, queue: &[Option<usize>]) -> bool {
        let Some(last) = queue.len().checked_sub(1) else {
            return false;
        };
        let at = queue.iter().position(|&stop| match stop {
            None => self.lamp,
            Some(i) => Some(view.ships[i].id.as_str()) == self.get(),
        });
        let next = match (at, forward) {
            (None, true) => 0,
            (None, false) => last,
            (Some(p), true) => (p + 1) % queue.len(),
            (Some(p), false) => p.checked_sub(1).unwrap_or(last),
        };
        if let Some(i) = queue[next] {
            self.pick(&view.ships[i].id);
        } else {
            self.lamp = true;
        }
        true
    }
}

#[cfg(test)]
mod tests;
