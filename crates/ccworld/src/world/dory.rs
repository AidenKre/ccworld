//! Dories: one small boat per live subagent, lowered from its ship, rowing out to fish close
//! around it, rowing back and hauled aboard. At most twelve are drawn per ship, and six across
//! the fleet.
//!
//! Must not know: sessions, files, cells, where a subagent count comes from.

#[cfg(test)]
mod edge_tests;
#[cfg(test)]
mod fleet_tests;
#[cfg(test)]
mod harbour_tests;
mod picture;
#[cfg(test)]
mod placing_tests;
mod plan;
#[cfg(test)]
mod room_tests;
mod search;
mod sprite;
#[cfg(test)]
mod tests;
mod water;
#[cfg(test)]
mod water_tests;
#[cfg(test)]
mod way_tests;

use std::collections::BTreeMap;

use super::canvas::Canvas;
use super::extent::Rect;
use super::fixed::{Fx, fx, mul, sin};
use super::fleet_draw::{DrawnShip, ShipDraw};
use super::geo::View;
use super::rng::hash2;
use super::ship::hull_len;
pub use picture::Look;
#[cfg(test)]
pub(crate) use plan::unremembered;
use plan::{Way, plans};
pub use water::Water;

/// The most dories drawn for one ship.
pub const MAX_DORIES: usize = 12;
/// The most dories drawn across the whole fleet. Each costs about 55 bytes a frame in the
/// benchmark, and twelve ships at `MAX_DORIES` each (144 dories) took the frame from 39.9 KB
/// to 47.7 KB against a 40 KB budget.
pub const FLEET_DORIES: usize = 6;
// One ship never gets more than the fleet cap, so its `Crew` always has room.
const _: () = assert!(FLEET_DORIES <= MAX_DORIES);
/// How long a dory takes to row between the hull and its fishing spot, in milliseconds.
pub const ROW_MS: u64 = 2_000;

/// The drift along the ship repeats this often; it divides the scene clock's wrap.
pub(crate) const SWAY_MS: u64 = 16_000;
/// The drift across the ship repeats this often; it divides the scene clock's wrap.
pub(crate) const BOB_MS: u64 = 4_000;
/// Drift moves in steps this long, so a fishing dory changes a pixel or two a second at
/// most: each moving thing costs about 260 bytes a frame. It divides both periods.
const DRIFT_STEP_MS: u64 = 800;
/// `ROW_MS` as the phase counter's type.
const ROW: u16 = 2_000;
/// Where one dory is in its trip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DoryPhase {
    /// On deck: not drawn.
    #[default]
    Aboard,
    /// Rowing out, `ms` milliseconds since it left the hull.
    Lowering {
        /// Milliseconds rowed.
        ms: u16,
    },
    /// Fishing at its spot.
    Out,
    /// Rowing back, `ms` milliseconds since it left its spot.
    Hauling {
        /// Milliseconds rowed.
        ms: u16,
    },
}

/// The dories of one ship, by index.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Crew {
    /// The phase of each dory.
    pub phases: [DoryPhase; MAX_DORIES],
}

impl Crew {
    /// Dories rowing out or fishing: the ones counted towards the subagent target.
    fn active(&self) -> usize {
        let on = |p: &&DoryPhase| matches!(p, DoryPhase::Lowering { .. } | DoryPhase::Out);
        self.phases.iter().filter(on).count()
    }

    /// Moves every dory `dt` milliseconds along its trip.
    fn step(&mut self, dt: u64) {
        let dt = u16::try_from(dt.min(ROW_MS)).unwrap_or(ROW);
        for p in &mut self.phases {
            *p = match *p {
                DoryPhase::Lowering { ms } if ms + dt >= ROW => DoryPhase::Out,
                DoryPhase::Lowering { ms } => DoryPhase::Lowering { ms: ms + dt },
                DoryPhase::Hauling { ms } if ms + dt >= ROW => DoryPhase::Aboard,
                DoryPhase::Hauling { ms } => DoryPhase::Hauling { ms: ms + dt },
                other => other,
            };
        }
    }

    /// Lowers or hauls one dory at a time until `target` are out. A dory still rowing out
    /// turns back from where it is.
    fn steer(&mut self, target: usize) {
        while self.active() < target {
            let Some(i) = self.phases.iter().position(|p| *p == DoryPhase::Aboard) else {
                break;
            };
            self.phases[i] = DoryPhase::Lowering { ms: 0 };
        }
        while self.active() > target {
            let out = self.phases.iter().rposition(|p| *p == DoryPhase::Out);
            let rowing = self
                .phases
                .iter()
                .rposition(|p| matches!(p, DoryPhase::Lowering { .. }));
            match (out, rowing) {
                (Some(i), _) => self.phases[i] = DoryPhase::Hauling { ms: 0 },
                (None, Some(i)) => {
                    if let DoryPhase::Lowering { ms } = self.phases[i] {
                        self.phases[i] = DoryPhase::Hauling { ms: ROW - ms };
                    }
                }
                (None, None) => break,
            }
        }
    }
}

/// Every ship's crew, by ship key.
#[derive(Debug, Default)]
pub struct Crews {
    /// The crew of each ship seen on the last call.
    crews: BTreeMap<u64, Crew>,
    /// When the last call was.
    last_ms: Option<u64>,
}

impl Crews {
    /// No crews yet.
    pub fn new() -> Crews {
        Crews::default()
    }

    /// Ships with a crew.
    pub fn len(&self) -> usize {
        self.crews.len()
    }

    /// Whether no ship has a crew.
    pub fn is_empty(&self) -> bool {
        self.crews.is_empty()
    }

    /// How many of the dories of the ship with `key`, counted from the first, hold all that are
    /// not aboard.
    pub fn in_use(&self, key: u64) -> usize {
        let last = |crew: &Crew| crew.phases.iter().rposition(|p| *p != DoryPhase::Aboard);
        self.crews.get(&key).and_then(last).map_or(0, |i| i + 1)
    }

    /// Moves every crew to `t_ms` and writes it into each draw's `fx.crew`. A ship wants
    /// one dory per subagent, and none while it is underway: they all ride aboard at once.
    /// The fleet's dories go out in the order of the ships' keys, so a ship keeps its dory
    /// when another appears earlier in `draws`. Ships missing from `draws` are forgotten.
    pub fn advance(&mut self, draws: &mut [ShipDraw], t_ms: u64) {
        let dt = self.last_ms.map_or(0, |last| t_ms.saturating_sub(last));
        self.last_ms = Some(t_ms);
        self.crews
            .retain(|key, _| draws.iter().any(|d| d.key == *key));
        let mut order: Vec<usize> = (0..draws.len()).collect();
        order.sort_by_key(|&i| draws[i].key);
        let wants: Vec<usize> = order
            .iter()
            .map(|&i| {
                let d = &draws[i];
                let n = usize::try_from(d.fx.subagents).unwrap_or(usize::MAX);
                if d.fx.underway { 0 } else { n }
            })
            .collect();
        let mut shares = vec![0; draws.len()];
        for (&i, share) in order.iter().zip(fair_shares(&wants, FLEET_DORIES)) {
            shares[i] = share;
        }
        for (d, share) in draws.iter_mut().zip(shares) {
            let crew = self.crews.entry(d.key).or_default();
            if d.fx.underway {
                *crew = Crew::default();
            } else {
                crew.step(dt);
                crew.steer(share);
            }
            d.fx.crew = *crew;
        }
    }
}

/// How many of `cap` dories each ship gets: one at a time to each ship still wanting more,
/// in turn, so a busy ship does not leave the others none.
fn fair_shares(wants: &[usize], cap: usize) -> Vec<usize> {
    let mut got = vec![0; wants.len()];
    let mut left = cap;
    while left > 0 && got.iter().zip(wants).any(|(g, w)| g < w) {
        for (g, w) in got.iter_mut().zip(wants) {
            if left > 0 && *g < *w {
                *g += 1;
                left -= 1;
            }
        }
    }
    got
}

/// The length of a dory at `view`'s zoom, in pixels: 13 at the fine zoom, 7 at the coarse one.
/// At the coarse zoom (136 x 40 cells) a dory of 3 pixels was lost against the water and the
/// ice, and the fine one was only twice that.
pub fn dory_size(view: &View) -> i32 {
    if view.s >= 230 { 13 } else { 7 }
}

/// Draws one dory, 7 or 13 pixels long (`size`; any other size draws as 7), with its top plank
/// at row `at.1` and its left edge at column `at.0`, its bow to the right when `facing_right`.
pub fn paint_dory(c: &mut Canvas, at: (i32, i32), facing_right: bool, size: i32) {
    sprite::paint(c, at, facing_right, size);
}

/// The pixels a dory placed at `at` (as in [`paint_dory`]) fills, as inclusive (left, top,
/// right, bottom): its sail, hull and shadow, without the glow of its lantern.
pub fn dory_box(view: &View, at: (i32, i32)) -> (i32, i32, i32, i32) {
    sprite::bounds(at, dory_size(view))
}

/// How far past its box a dory at rest can still change a pixel: the reach of its lantern's
/// glow and the sway of the water. A box built from this does not shake with the drift.
pub fn dory_margin(view: &View) -> i32 {
    sprite::glow_reach(dory_size(view)) + view.len(fx(3), 1)
}

/// A dory's box in world units. Every slot is this wide and tall at the coarse zoom, the one
/// that makes it largest.
const BOAT_W: i32 = 14;
/// How far a ship's sprite, with its bowsprit and stern, reaches past half its hull, at most,
/// in world units: 25 world units from the middle of a brig's hull at either zoom, a ship's 29,
/// against a half hull of 14 and 17. The same on both sides, as the sprite is turned by the
/// ship's heading.
const SPRITE_EXTRA: i32 = 13;
/// The room kept between a dory and the hull or its neighbour across: the sway moves each by
/// 2.5 world units, so two of them can close by five.
const GAP_X: i32 = 8;
/// The distance between rows of dories: the box, its shadow and a little room for the bob.
const PITCH_Y: i32 = 18;
/// Where the dories of one side go, in the order they are lowered: the column away from the
/// hull (0 next to it) and the world units down from the waterline. The second column is a
/// half row out of step so a dory sits in the gap of the one beside it.
const SLOTS: [(i32, i32); 6] = [
    (0, 0),
    (0, PITCH_Y),
    (0, -PITCH_Y),
    (1, PITCH_Y / 2),
    (1, -PITCH_Y / 2),
    (1, PITCH_Y * 3 / 2),
];
// Two sides of `SLOTS` hold every dory a ship can have.
const _: () = assert!(2 * SLOTS.len() == MAX_DORIES);

/// From the middle of a ship to the farthest its sprite reaches to a side, in world units.
fn half_width(hull: Fx) -> Fx {
    hull / 2 + fx(SPRITE_EXTRA)
}

/// Where dory `j` of a ship keeps to, as the world offsets of the left edge and top plank of its
/// box from the ship, and whether its bow points right. Even dories keep to the east of the
/// hull and odd ones to the west, each in its own slot, so no two dories and no dory and the hull
/// ever overlap, with the sway allowed for. Only the way a bow points is the ship's own choice.
fn spot(key: u64, j: usize, hull: Fx) -> (Fx, Fx, bool) {
    let h = hash2(key, i32::try_from(j).unwrap_or(0), 0);
    let (column, down) = SLOTS[(j / 2).min(SLOTS.len() - 1)];
    let reach = GAP_X + column * (BOAT_W + GAP_X);
    let east = j.is_multiple_of(2);
    let outward = (h >> 17) & 1 == 0;
    let x = if east {
        half_width(hull) + fx(reach)
    } else {
        -half_width(hull) - fx(reach + BOAT_W)
    };
    (x, fx(down), east == outward)
}

/// How far a fishing dory is off its spot, in world units, `ms` into the scene clock.
fn drift(j: usize, ms: u64) -> (Fx, Fx) {
    let ms = ms / DRIFT_STEP_MS * DRIFT_STEP_MS;
    let turn = |period: u64| Fx::try_from(ms % period * 1608 / period).unwrap_or(0);
    let phase = i32::try_from(j).unwrap_or(0) * 435;
    (
        mul(640, sin(turn(SWAY_MS) + phase)),
        mul(154, sin(turn(BOB_MS) + phase)),
    )
}

/// `from` moved `ms` of `ROW_MS` of the way to `to`.
fn lerp(from: (i32, i32), to: (i32, i32), ms: u16) -> (i32, i32) {
    let along = |a: i32, b: i32| a + (b - a) * i32::from(ms) / i32::from(ROW);
    (along(from.0, to.0), along(from.1, to.1))
}

/// `along` moved `ms` of `ROW_MS` of the way from its first point to its last, and then by `ms`
/// of `ROW_MS` of the way from its last point to `out`: a way round obstacles, ending at a spot
/// at rest, with the drift at the spot coming in as the dory nears it.
fn follow(along: &[(i32, i32)], out: (i32, i32), ms: u16) -> (i32, i32) {
    let Some(&rest) = along.last() else {
        return out;
    };
    let last = i32::try_from(along.len() - 1).unwrap_or(0);
    let i = usize::try_from(last * i32::from(ms) / i32::from(ROW)).unwrap_or(0);
    let at = along.get(i).copied().unwrap_or(rest);
    let (dx, dy) = (out.0 - rest.0, out.1 - rest.1);
    let part = |d: i32| d * i32::from(ms) / i32::from(ROW);
    (at.0 + part(dx), at.1 + part(dy))
}

/// Whether every dory of `ship` is aboard. A ship under way keeps them all aboard and moves
/// every frame, and working out the plans of each place it passes was most of a frame's cost.
pub fn all_aboard(ship: &ShipDraw) -> bool {
    ship.fx.crew.phases.iter().all(|p| *p == DoryPhase::Aboard)
}

/// Where each dory of `ship` that is not aboard and has open water in reach keeps to, as the
/// point [`paint_dory`] is given (left edge, top plank) when it is not drifting: the same on every
/// frame, so a box built from these does not shake with the sway of the water. `water` is
/// `view`'s own.
pub fn dory_rest_points(view: &View, water: &Water, ship: &ShipDraw) -> Vec<(i32, i32)> {
    if all_aboard(ship) {
        return Vec::new();
    }
    let plans = plans(view, water, ship);
    ship.fx
        .crew
        .phases
        .iter()
        .zip(plans.iter())
        .filter(|(phase, _)| **phase != DoryPhase::Aboard)
        .filter_map(|(_, plan)| plan.as_ref())
        .map(|p| view.to_screen(ship.x + p.off.0, ship.y + p.off.1))
        .collect()
}

/// The box of all the water the first `count` dories of `ship` row over and fish on, with the
/// room their drift and the glow of their lanterns take; `None` where none of them has any.
/// `water` is `view`'s own.
pub fn dory_waters(view: &View, water: &Water, ship: &ShipDraw, count: usize) -> Option<Rect> {
    if count == 0 {
        return None;
    }
    let room = dory_margin(view);
    let middle = view.to_screen(ship.x, ship.y);
    let plans = plans(view, water, ship);
    let points = plans.iter().take(count).flatten().flat_map(|plan| {
        let spot = view.to_screen(ship.x + plan.off.0, ship.y + plan.off.1);
        let way = match &plan.way {
            Way::Straight => &[],
            Way::Round(along) => &along[..],
        };
        [middle, spot].into_iter().chain(way.iter().copied())
    });
    let boxes = points.map(|at| {
        let b = dory_box(view, at);
        Rect {
            x0: b.0 - room,
            y0: b.1 - room,
            x1: b.2 + room,
            y1: b.3 + room,
        }
    });
    boxes.reduce(Rect::union)
}

/// One dory on the water in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Afloat {
    /// Its ship's `ShipDraw::key` and its place in the crew: the same while it is out.
    pub key: (u64, u32),
    /// The screen point [`paint_dory`] is given.
    pub at: (i32, i32),
    /// The picture it shows.
    pub look: Look,
}

/// Draws the dories of `ship` over `c`, as [`place_dories`] places them, and returns the screen
/// point of each one.
#[cfg(test)]
pub(crate) fn paint_dories(
    c: &mut Canvas,
    view: &View,
    water: &Water,
    ship: &ShipDraw,
    drawn: &DrawnShip,
    t: Fx,
) -> Vec<(i32, i32)> {
    let afloat = place_dories(view, water, ship, drawn, t);
    for dory in &afloat {
        paint_dory(c, dory.at, dory.look.right, dory.look.size);
    }
    afloat.iter().map(|d| d.at).collect()
}

/// The dories of `ship`, whose sprite is at `drawn`, at scene time `t` (1/256 s): none of them
/// is painted. Every dory keeps to open water while it rows and fishes; one with no open water
/// in reach is never on it, though it still counts as out. `water` is `view`'s own.
pub fn place_dories(
    view: &View,
    water: &Water,
    ship: &ShipDraw,
    drawn: &DrawnShip,
    t: Fx,
) -> Vec<Afloat> {
    let ms = u64::try_from(t).unwrap_or(0) * 1000 / 256;
    let size = dory_size(view);
    let (x0, _, x1, _) = dory_box(view, (0, 0));
    let hull = hull_len(ship.look.rig);
    let half = view.len(half_width(hull), 5);
    let mid = drawn.spot.0;
    if all_aboard(ship) {
        return Vec::new();
    }
    let plans = plans(view, water, ship);
    let mut afloat = Vec::new();
    for ((j, phase), plan) in ship.fx.crew.phases.iter().enumerate().zip(plans.iter()) {
        let Some(plan) = plan.as_ref().filter(|_| *phase != DoryPhase::Aboard) else {
            continue;
        };
        let (ox, oy) = plan.off;
        let (sway, bob) = drift(j, ms);
        let out = view.to_screen(ship.x + ox + sway, ship.y + oy + bob);
        // It is lowered from, and hauled to, the farthest reach of the ship's sprite on its own
        // side: half the hull plus `SPRITE_EXTRA` for the bowsprit or stern.
        let edge = if ox > 0 {
            mid + half
        } else {
            mid - half - (x1 - x0 + 1)
        };
        let at = match (&plan.way, *phase) {
            (Way::Straight, DoryPhase::Lowering { ms }) => lerp((edge, drawn.waterline), out, ms),
            (Way::Straight, DoryPhase::Hauling { ms }) => lerp(out, (edge, drawn.waterline), ms),
            (Way::Round(along), DoryPhase::Lowering { ms }) => follow(along, out, ms),
            (Way::Round(along), DoryPhase::Hauling { ms }) => follow(along, out, ROW - ms),
            _ => out,
        };
        afloat.push(Afloat {
            key: (ship.key, u32::try_from(j).unwrap_or(0)),
            at,
            look: Look {
                size,
                right: plan.right,
            },
        });
    }
    afloat
}
