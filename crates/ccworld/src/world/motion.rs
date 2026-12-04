//! Ships sailing between slots: when a ship's slot changes it follows a sea route from where
//! it is to the new slot at a fixed speed, facing the way it goes, with a wake.
//!
//! Must not know: sessions, files, cells, the pixel size.

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use super::fixed::Fx;
use super::fleet_draw::ShipDraw;
use super::route::{Route, SeaGrid};

/// How fast a ship sails, in world units a second.
pub const SPEED_UNITS_PER_S: i32 = 30;
/// The shortest a voyage takes, however near its slot.
pub const VOYAGE_MIN_MS: u64 = 2_000;
/// The longest a voyage takes, however far its slot.
pub const VOYAGE_MAX_MS: u64 = 5_000;
/// Routes planned in one `advance` at most: a route is an A* over about 8k cells.
pub const ROUTES_PER_TICK: usize = 3;

/// How long a voyage of `len_units` world units takes: its length at `SPEED_UNITS_PER_S`,
/// held between `VOYAGE_MIN_MS` and `VOYAGE_MAX_MS`.
pub fn duration_ms(len_units: i32) -> u64 {
    let speed = u64::from(SPEED_UNITS_PER_S.unsigned_abs());
    let ms = u64::try_from(len_units).unwrap_or(0) * 1000 / speed;
    ms.clamp(VOYAGE_MIN_MS, VOYAGE_MAX_MS)
}

/// Where a ship lies and which way it faces: x, y and `mirror`.
type Spot = (Fx, Fx, bool);

/// What a ship is doing between its slots.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Leg {
    /// Lying at its slot.
    Moored,
    /// Its slot changed at this time and it waits, where it is, for a route.
    Waiting(u64),
    /// Sailing `route` from `start` for `duration` milliseconds.
    Sailing {
        /// The way it sails.
        route: Route,
        /// When it set off.
        start: u64,
        /// How long the voyage takes.
        duration: u64,
    },
}

/// One ship's progress.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Pose {
    /// The slot it lies at or is bound for, with the slot's own facing.
    target: Spot,
    /// Where it lies while it is not sailing.
    rest: Spot,
    /// What it is doing.
    leg: Leg,
}

impl Pose {
    /// Where the ship is at `t_ms`, and which way it faces.
    fn spot(&self, t_ms: u64) -> Spot {
        match &self.leg {
            Leg::Sailing {
                route,
                start,
                duration,
            } => {
                let gone = t_ms.saturating_sub(*start);
                if gone < *duration {
                    let p = route.at(u32::try_from(gone * 1000 / duration).unwrap_or(1000));
                    (p.x, p.y, p.heading_left)
                } else {
                    self.target
                }
            }
            Leg::Moored | Leg::Waiting(_) => self.rest,
        }
    }

    /// Puts the ship of `d` where it is at `t_ms`, moored once its voyage is over.
    fn apply(&mut self, d: &mut ShipDraw, t_ms: u64) {
        (d.x, d.y, d.mirror) = self.spot(t_ms);
        match self.leg {
            Leg::Sailing {
                start, duration, ..
            } if t_ms.saturating_sub(start) < duration => {
                d.wake = true;
                d.cable = false;
                d.fx.underway = true;
            }
            Leg::Sailing { .. } => {
                self.rest = self.target;
                self.leg = Leg::Moored;
            }
            Leg::Moored | Leg::Waiting(_) => {}
        }
    }
}

/// Every ship's voyage, by `ShipDraw::key`. Holds only the keys of the last `advance`.
#[derive(Debug, Default)]
pub struct Motion {
    /// The sea routes run over: built by the first `advance`, with the first frame, and kept,
    /// so a voyage never pays for it (about 5 ms).
    grid: Option<SeaGrid>,
    /// Each ship's progress.
    poses: BTreeMap<u64, Pose>,
}

impl Motion {
    /// No ships yet.
    pub fn new() -> Motion {
        Motion::default()
    }

    /// Moves each of `draws` from its slot (the target) to where the ship is at `t_ms`. A new
    /// key lies at its slot. A changed slot sets the ship sailing from where it is, once a
    /// route is planned for it: at most `ROUTES_PER_TICK` a call, longest waiting first, and a
    /// waiting ship stays where it is. Underway it takes the route's point and heading, a
    /// wake, no cable and `fx.underway`; arrived, the draw is left as it came. Keys missing
    /// from `draws` are forgotten.
    pub fn advance(&mut self, draws: &mut [ShipDraw], t_ms: u64) {
        let grid = self.grid.get_or_insert_with(SeaGrid::new);
        self.poses
            .retain(|key, _| draws.iter().any(|d| d.key == *key));
        for d in draws.iter() {
            let target = (d.x, d.y, d.mirror);
            let pose = self.poses.entry(d.key).or_insert(Pose {
                target,
                rest: target,
                leg: Leg::Moored,
            });
            if pose.target != target {
                pose.rest = pose.spot(t_ms);
                pose.target = target;
                // Already at the slot's place: only the facing changes, with no voyage.
                pose.leg = if (pose.rest.0, pose.rest.1) == (d.x, d.y) {
                    pose.rest = target;
                    Leg::Moored
                } else {
                    Leg::Waiting(t_ms)
                };
            }
        }
        plan(grid, &mut self.poses, t_ms);
        for d in draws.iter_mut() {
            if let Some(pose) = self.poses.get_mut(&d.key) {
                pose.apply(d, t_ms);
            }
        }
    }

    /// Ships sailing as of the last `advance`.
    pub fn underway(&self) -> usize {
        self.poses
            .values()
            .filter(|p| matches!(p.leg, Leg::Sailing { .. }))
            .count()
    }

    /// Ships known.
    pub fn len(&self) -> usize {
        self.poses.len()
    }

    /// Whether no ship is known.
    pub fn is_empty(&self) -> bool {
        self.poses.is_empty()
    }
}

/// Plans routes on `grid` for the ships of `poses` that have waited longest,
/// `ROUTES_PER_TICK` at most, each setting off at `t_ms`.
fn plan(grid: &SeaGrid, poses: &mut BTreeMap<u64, Pose>, t_ms: u64) {
    let mut waiting: Vec<(u64, u64)> = poses
        .iter()
        .filter_map(|(&key, p)| match p.leg {
            Leg::Waiting(since) => Some((since, key)),
            _ => None,
        })
        .collect();
    waiting.sort_unstable();
    for (_, key) in waiting.into_iter().take(ROUTES_PER_TICK) {
        if let Some(p) = poses.get_mut(&key) {
            let route = grid.route((p.rest.0, p.rest.1), (p.target.0, p.target.1));
            let duration = duration_ms(route.len_units());
            p.leg = Leg::Sailing {
                route,
                start: t_ms,
                duration,
            };
        }
    }
}
