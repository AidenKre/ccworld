//! Ships sailing between slots: when a ship's slot changes it follows a sea route from where
//! it is to the new slot at a fixed speed, facing the way it goes, with a wake. A new ship
//! sails in from the side edge nearer its slot; a ship that goes away sails off to the nearer
//! edge as a ghost and is forgotten when it gets there. When the view changes, every ship
//! snaps to its slot: nothing sails because a window was resized.
//!
//! Must not know: sessions, files, cells. It holds the `View` only to read the world extent
//! that is on screen (the sail edges and the sea grid), never pixels or drawing.

#[cfg(test)]
mod resize_tests;
#[cfg(test)]
mod step_tests;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use super::effects::ShipFx;
use super::fixed::Fx;
use super::fleet_draw::ShipDraw;
use super::geo::View;
use super::route::{Route, SeaGrid, sail_edges};

/// How fast a ship sails, in world units a second.
pub const SPEED_UNITS_PER_S: i32 = 30;
/// The shortest a voyage takes, however near its slot.
pub const VOYAGE_MIN_MS: u64 = 2_000;
/// The longest a voyage takes, however far its slot.
pub const VOYAGE_MAX_MS: u64 = 5_000;
/// Routes planned in one `advance` at most: a route is an A* over about 8k cells.
pub const ROUTES_PER_TICK: usize = 3;
/// The longest a ship there at startup takes to sail in: twelve ships set off within four
/// ticks, so the whole fleet is in place within 5 s of the first frame.
pub const STARTUP_SAIL_MAX_MS: u64 = 4_000;
/// Ghosts sailing off at once at most; past this the oldest is dropped.
pub const MAX_GHOSTS: usize = 12;

/// How long a voyage of `len_units` world units takes: its length at `SPEED_UNITS_PER_S`,
/// held between `VOYAGE_MIN_MS` and `VOYAGE_MAX_MS`.
pub fn duration_ms(len_units: i32) -> u64 {
    let speed = u64::from(SPEED_UNITS_PER_S.unsigned_abs());
    let ms = u64::try_from(len_units).unwrap_or(0) * 1000 / speed;
    ms.clamp(VOYAGE_MIN_MS, VOYAGE_MAX_MS)
}

/// The one of the side `edges` (left, right) nearer world x `x`, the left one on a tie.
fn nearer_edge(x: Fx, (left, right): (Fx, Fx)) -> Fx {
    if x - left <= right - x { left } else { right }
}

/// Where a ship lies and which way it faces: x, y and `mirror`.
type Spot = (Fx, Fx, bool);

/// What a ship is doing between its slots.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Leg {
    /// Lying at its slot.
    Moored,
    /// Its slot changed and it waits, where it is, for a route.
    Waiting {
        /// When the slot changed.
        since: u64,
        /// The longest the voyage may take.
        max_ms: u64,
    },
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
    /// The ship as last drawn; a ghost is drawn from it.
    draw: ShipDraw,
    /// When its key went missing, while it sails off as a ghost.
    gone: Option<u64>,
}

impl Pose {
    /// A ship new at `t_ms`, waiting off the side edge nearer its slot to sail in within
    /// `max_ms`, facing the picture.
    fn sail_in(d: &ShipDraw, t_ms: u64, max_ms: u64, edges: (Fx, Fx)) -> Pose {
        let edge = nearer_edge(d.x, edges);
        Pose {
            target: (d.x, d.y, d.mirror),
            rest: (edge, d.y, edge == edges.1),
            leg: Leg::Waiting {
                since: t_ms,
                max_ms,
            },
            draw: d.clone(),
            gone: None,
        }
    }

    /// At rest at its slot, with no voyage.
    fn moor(&mut self) {
        self.rest = self.target;
        self.leg = Leg::Moored;
    }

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
            Leg::Moored | Leg::Waiting { .. } => self.rest,
        }
    }

    /// Bound for `target` from `t_ms`: a changed slot sets the ship waiting for a route from
    /// where it is, or turns it at once when only the facing changed.
    fn head_for(&mut self, target: Spot, t_ms: u64) {
        if self.target == target {
            return;
        }
        self.rest = self.spot(t_ms);
        self.target = target;
        self.leg = if (self.rest.0, self.rest.1) == (target.0, target.1) {
            self.rest = target;
            Leg::Moored
        } else {
            Leg::Waiting {
                since: t_ms,
                max_ms: VOYAGE_MAX_MS,
            }
        };
    }

    /// Turns the ship into a ghost at `t_ms`: its last draw with no effects but `underway`,
    /// a wake and no cable, bound for the side edge nearer where it is. It is forgotten on
    /// arrival, so its facing there is never drawn: the target keeps the one it has.
    fn sail_off(&mut self, t_ms: u64, edges: (Fx, Fx)) {
        let (x, y, facing) = self.spot(t_ms);
        let edge = nearer_edge(x, edges);
        self.gone = Some(t_ms);
        self.draw.fx = ShipFx {
            underway: self.draw.fx.underway,
            ..ShipFx::default()
        };
        self.draw.wake = true;
        self.draw.cable = false;
        self.head_for((edge, y, facing), t_ms);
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
            Leg::Moored | Leg::Waiting { .. } => {}
        }
    }
}

/// Every ship's voyage, by `ShipDraw::key`: the keys of the last `advance` and at most
/// `MAX_GHOSTS` ghosts.
#[derive(Debug)]
pub struct Motion {
    /// The view the ships sail in; `View::new(1)`, the 136 x 40 one, until `resize` is told
    /// another.
    view: View,
    /// The world x ships sail in from and off to on the left and on the right: beyond `view`.
    edges: (Fx, Fx),
    /// The sea routes run over: built by the first `advance` after the view was set, with
    /// that frame, and kept, so a voyage never pays for it (about 5 ms at 136 x 40).
    grid: Option<SeaGrid>,
    /// Each ship's progress, ghosts included.
    poses: BTreeMap<u64, Pose>,
    /// Whether the next `advance` snaps the ships again, after it has set their slots: a view
    /// that changed may have moved the slots too.
    resnap: bool,
    /// Whether the next `advance` snaps every ship, new ones included.
    settle: bool,
    /// The keys the next `advance` puts at their slot, or forgets, without a voyage.
    jumps: Vec<u64>,
    /// Whether an `advance` has had a ship: the ships of the first such call sail in within
    /// `STARTUP_SAIL_MAX_MS`.
    started: bool,
}

impl Default for Motion {
    fn default() -> Motion {
        let view = View::new(1);
        Motion {
            view,
            edges: sail_edges(&view),
            grid: None,
            poses: BTreeMap::new(),
            resnap: false,
            settle: false,
            jumps: Vec::new(),
            started: false,
        }
    }
}

impl Motion {
    /// No ships yet, in the 136 x 40 view.
    pub fn new() -> Motion {
        Motion::default()
    }

    /// Tells the motion the view the ships are drawn in. A view other than the last one
    /// snaps every ship to its slot, with no voyage under way, drops the ghosts, and has the
    /// next `advance` plan on a grid and edges of the new view, and snap again once it has
    /// given the ships the slots of the new view; the same view changes nothing.
    pub fn resize(&mut self, view: &View) {
        if *view == self.view {
            return;
        }
        self.view = *view;
        self.edges = sail_edges(view);
        self.grid = None;
        self.resnap = true;
        snap(&mut self.poses);
    }

    /// Forgets what is only worked out from the view, for tests that judge what is kept.
    #[cfg(test)]
    pub(crate) fn cool(&mut self) {
        self.edges = sail_edges(&self.view);
        self.grid = None;
    }

    /// Has the next `advance` put every ship, one new to it included, straight at its slot and
    /// forget the ghosts: for a picture drawn again after nobody could see it.
    pub fn settle(&mut self) {
        self.settle = true;
    }

    /// Has the next `advance` put the ships of `keys` straight at their slot when they come,
    /// and forget them with no ghost when they go.
    pub fn jump(&mut self, keys: Vec<u64>) {
        self.jumps = keys;
    }

    /// Moves each of `draws` from its slot (the target) to where the ship is at `t_ms`, and
    /// returns the ghosts to draw after them. A new key sails in from the side edge nearer its
    /// slot, at the slot's y. A changed slot sets the ship sailing from where it is. Either way
    /// it waits where it is for a route: at most `ROUTES_PER_TICK` a call, ghosts included,
    /// longest waiting first. Underway it takes the route's point and heading, a wake, no
    /// cable and `fx.underway`; arrived, the draw is left as it came. A key drawn last call
    /// and missing now sails off to the nearer side edge as a ghost and is forgotten there; a
    /// ghost whose key comes back sails on from where it is to its new slot.
    pub fn advance(&mut self, draws: &mut [ShipDraw], t_ms: u64) -> Vec<ShipDraw> {
        let view = self.view;
        let edges = self.edges;
        let grid = self.grid.get_or_insert_with(|| SeaGrid::for_view(&view));
        let sail_in_ms = if self.started {
            VOYAGE_MAX_MS
        } else {
            STARTUP_SAIL_MAX_MS
        };
        self.started |= !draws.is_empty();
        let jumps = std::mem::take(&mut self.jumps);
        let here = |key: &u64| draws.iter().any(|d| d.key == *key);
        self.poses
            .retain(|key, _| here(key) || !jumps.contains(key));
        for (key, pose) in &mut self.poses {
            if pose.gone.is_none() && !draws.iter().any(|d| d.key == *key) {
                pose.sail_off(t_ms, edges);
            }
        }
        let mut fresh = Vec::new();
        for d in draws.iter() {
            match self.poses.get_mut(&d.key) {
                Some(pose) => {
                    pose.gone = None;
                    pose.head_for((d.x, d.y, d.mirror), t_ms);
                }
                None => fresh.push(d),
            }
        }
        // After the slots of the new view reached the ships there already, not before the
        // ships that come now: those sail in.
        if std::mem::take(&mut self.resnap) {
            snap(&mut self.poses);
        }
        for d in fresh {
            self.poses
                .insert(d.key, Pose::sail_in(d, t_ms, sail_in_ms, edges));
        }
        if std::mem::take(&mut self.settle) {
            snap(&mut self.poses);
        }
        for key in &jumps {
            if let Some(pose) = self.poses.get_mut(key) {
                pose.moor();
            }
        }
        drop_oldest_ghosts(&mut self.poses);
        plan(grid, &mut self.poses, t_ms);
        for d in draws.iter_mut() {
            if let Some(pose) = self.poses.get_mut(&d.key) {
                pose.apply(d, t_ms);
                pose.draw.clone_from(d);
            }
        }
        let mut ghosts = Vec::new();
        self.poses.retain(|_, p| {
            if p.gone.is_none() {
                return true;
            }
            let mut d = p.draw.clone();
            p.apply(&mut d, t_ms);
            let sailing = p.leg != Leg::Moored;
            if sailing {
                ghosts.push(d);
            }
            sailing
        });
        ghosts
    }

    /// The thousandths of its voyage the ship `key` has done at `t_ms`: 0 while it waits for a
    /// route, and `None` for a moored ship or a key not seen.
    pub fn voyage(&self, key: u64, t_ms: u64) -> Option<i32> {
        match &self.poses.get(&key)?.leg {
            Leg::Moored => None,
            Leg::Waiting { .. } => Some(0),
            Leg::Sailing {
                start, duration, ..
            } => {
                let gone = t_ms.saturating_sub(*start).min(*duration);
                i32::try_from(gone * 1000 / (*duration).max(1)).ok()
            }
        }
    }

    /// Whether the ship `key` was sailing its route at the last `advance`; one that waits for
    /// a route lies still.
    pub fn is_sailing(&self, key: u64) -> bool {
        self.poses
            .get(&key)
            .is_some_and(|p| matches!(p.leg, Leg::Sailing { .. }))
    }

    /// Ships of the last `advance` that are sailing.
    pub fn underway(&self) -> usize {
        self.live()
            .filter(|p| matches!(p.leg, Leg::Sailing { .. }))
            .count()
    }

    /// Ships of the last `advance`.
    pub fn len(&self) -> usize {
        self.live().count()
    }

    /// Whether the last `advance` had no ship.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Ghosts still sailing off.
    pub fn ghosts(&self) -> usize {
        self.poses.len() - self.len()
    }

    /// The poses that are not ghosts.
    fn live(&self) -> impl Iterator<Item = &Pose> {
        self.poses.values().filter(|p| p.gone.is_none())
    }
}

/// Every live ship of `poses` at rest at its slot with no voyage; the ghosts forgotten.
fn snap(poses: &mut BTreeMap<u64, Pose>) {
    poses.retain(|_, p| p.gone.is_none());
    for pose in poses.values_mut() {
        pose.moor();
    }
}

/// Forgets the oldest ghosts of `poses` until at most `MAX_GHOSTS` are left.
fn drop_oldest_ghosts(poses: &mut BTreeMap<u64, Pose>) {
    let mut ghosts: Vec<(u64, u64)> = poses
        .iter()
        .filter_map(|(&key, p)| Some((p.gone?, key)))
        .collect();
    let extra = ghosts.len().saturating_sub(MAX_GHOSTS);
    ghosts.sort_unstable();
    for (_, key) in &ghosts[..extra] {
        poses.remove(key);
    }
}

/// Plans routes on `grid` for the ships of `poses` that have waited longest,
/// `ROUTES_PER_TICK` at most, each setting off at `t_ms`.
fn plan(grid: &SeaGrid, poses: &mut BTreeMap<u64, Pose>, t_ms: u64) {
    let mut waiting: Vec<(u64, u64, u64)> = poses
        .iter()
        .filter_map(|(&key, p)| match p.leg {
            Leg::Waiting { since, max_ms } => Some((since, key, max_ms)),
            _ => None,
        })
        .collect();
    waiting.sort_unstable();
    for (_, key, max_ms) in waiting.into_iter().take(ROUTES_PER_TICK) {
        if let Some(p) = poses.get_mut(&key) {
            let route = grid.route((p.rest.0, p.rest.1), (p.target.0, p.target.1));
            let duration = duration_ms(route.len_units()).min(max_ms);
            p.leg = Leg::Sailing {
                route,
                start: t_ms,
                duration,
            };
        }
    }
}
