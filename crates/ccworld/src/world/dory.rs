//! Dories: one small boat per live subagent, lowered from its ship, rowing out to fish close
//! around it, rowing back and hauled aboard. At most twelve are drawn per ship.
//!
//! Must not know: sessions, files, cells, where a subagent count comes from.

#[cfg(test)]
mod fleet_tests;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use ccworld_term::Rgb;

use super::canvas::{Canvas, shade};
use super::fixed::{Fx, fx, mul, sin};
use super::fleet_draw::{DrawnShip, ShipDraw};
use super::geo::{View, land};
use super::rng::hash2;
use super::ship::hull_len;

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
/// The planks of a dory.
const HULL: Rgb = Rgb::new(128, 90, 56);
/// Lantern light at the bow.
const AMBER: Rgb = Rgb::new(255, 196, 92);
/// The lantern's flame.
const GOLD: Rgb = Rgb::new(255, 214, 110);
/// Shadow under the hull.
const SHADOW: Rgb = Rgb::new(2, 6, 16);
/// Water inside the boat.
const WATER: Rgb = Rgb::new(44, 52, 72);
/// Foam off the oars.
const FOAM: Rgb = Rgb::new(210, 206, 190);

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

/// The size of a dory at `view`'s zoom: 7, 5 or 3 pixels long.
pub fn dory_size(view: &View) -> i32 {
    // 0.9 and 0.62 in 1/256.
    if view.s >= 230 {
        7
    } else if view.s >= 159 {
        5
    } else {
        3
    }
}

/// Draws one dory with its top-left at `at`, 7, 5 or 3 pixels long (`size`; any other size
/// draws as 3), its bow to the right when `facing_right`.
pub fn paint_dory(c: &mut Canvas, at: (i32, i32), facing_right: bool, size: i32) {
    let (x, y) = at;
    let (bow, stern, dir) = if facing_right {
        (x + size - 1, x, 1)
    } else {
        (x, x + size - 1, -1)
    };
    match size {
        7 => {
            c.hline(x + 1, x + 5, y - 1, shade(HULL, 192), 256);
            c.hline(x + 1, x + 5, y, shade(HULL, 346), 256);
            c.blend(x + 3, y, WATER, 256);
            c.hline(x, x + 6, y + 1, HULL, 256);
            c.hline(x + 1, x + 5, y + 2, shade(HULL, 141), 256);
            c.hline(x + 2, x + 7, y + 3, SHADOW, 77);
            for i in [2, 4, 6] {
                c.blend(stern - dir * i, y + 2, FOAM, 128);
            }
            c.blend(bow, y + 4, AMBER, 77);
            c.blend(bow, y + 6, AMBER, 41);
        }
        5 => {
            c.hline(x + 1, x + 3, y, shade(HULL, 346), 256);
            c.blend(x + 2, y, WATER, 256);
            c.hline(x, x + 4, y + 1, HULL, 256);
            c.hline(x + 1, x + 5, y + 2, SHADOW, 77);
            c.blend(bow, y + 3, AMBER, 64);
        }
        _ => {
            c.hline(x, x + 2, y, HULL, 256);
            c.hline(x + 1, x + 3, y + 1, SHADOW, 64);
        }
    }
    c.blend(bow, y - 1, GOLD, 256);
    let (radius, a) = match size {
        7 => (3, 102),
        5 => (2, 102),
        _ => (2, 77),
    };
    c.glow((bow, y - 1), AMBER, radius, a);
}

/// Where dory `j` of a ship keeps to, as world offsets from the ship and whether its bow
/// points right: on either side of the hull, a little off its line, bow out or along.
fn spot(key: u64, j: usize, hull: Fx) -> (Fx, Fx, bool) {
    let h = hash2(key, i32::try_from(j).unwrap_or(0), 0);
    let reach = i32::try_from(h % 35).unwrap_or(0) + 6;
    let east = (h >> 16) & 1 == 1;
    let side = if east { 1 } else { -1 };
    let dy = i32::try_from((h >> 8) & 0xff).unwrap_or(0) % 31 - 14;
    let outward = (h >> 17) & 1 == 0;
    (fx(side * reach) + side * hull / 2, fx(dy), east == outward)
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

/// Where each dory of `ship` that is not aboard keeps to, as the top-left screen pixel it is
/// drawn at when it is not drifting: the same on every frame, so a box built from these does
/// not shake with the sway of the water.
pub fn dory_rest_points(view: &View, ship: &ShipDraw) -> Vec<(i32, i32)> {
    let hull = hull_len(ship.look.rig);
    ship.fx
        .crew
        .phases
        .iter()
        .enumerate()
        .filter(|(_, phase)| **phase != DoryPhase::Aboard)
        .map(|(j, _)| {
            let (ox, oy, _) = spot(ship.key, j, hull);
            view.to_screen(ship.x + ox, ship.y + oy)
        })
        .collect()
}

/// Draws the dories of `ship`, whose sprite is at `drawn`, at scene time `t` (1/256 s), and
/// returns the screen point of each one drawn. A dory over land or off the open sea is
/// left out; it still counts as out.
pub fn paint_dories(
    c: &mut Canvas,
    view: &View,
    ship: &ShipDraw,
    drawn: &DrawnShip,
    t: Fx,
) -> Vec<(i32, i32)> {
    let ms = u64::try_from(t).unwrap_or(0) * 1000 / 256;
    let size = dory_size(view);
    let hull = hull_len(ship.look.rig);
    let half = view.len(hull, 9) / 2;
    let mid = drawn.spot.0;
    let edge = if ship.mirror { mid + half } else { mid - half };
    let stern = (edge, drawn.waterline);
    let mut points = Vec::new();
    for (j, phase) in ship.fx.crew.phases.iter().enumerate() {
        if *phase == DoryPhase::Aboard {
            continue;
        }
        let (ox, oy, right) = spot(ship.key, j, hull);
        let (sway, bob) = drift(j, ms);
        let out = view.to_screen(ship.x + ox + sway, ship.y + oy + bob);
        let at = match *phase {
            DoryPhase::Lowering { ms } => lerp(stern, out, ms),
            DoryPhase::Hauling { ms } => lerp(out, stern, ms),
            _ => out,
        };
        if on_water(view, at, size) {
            paint_dory(c, at, right, size);
            points.push(at);
        }
    }
    points
}

/// Whether a dory at `at` lies on open sea: on a sea row, none of its outline on land.
fn on_water(view: &View, at: (i32, i32), size: i32) -> bool {
    let (x, y) = at;
    view.on_sea_row(y)
        && (x..=x + size).all(|px| {
            [y - 1, y + 3].into_iter().all(|py| {
                let (wx, wy) = view.to_world(px, py);
                land(wx, wy).is_none()
            })
        })
}
