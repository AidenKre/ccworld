//! Where the fair stands: a plot of two rows of tents with a rink between them, set down on
//! the ice as near as it fits to its usual place south west of the island. A tent whose site
//! is taken stands beside it, or is left out. The whole is worked out for all eight tents, so
//! none moves when another comes down.
//!
//! Must not know: how many tents are up, the time, how a tent or a skater is painted, what
//! takes the places it is told are taken.

use crate::world::dory::Water;
use crate::world::extent::Rect;
use crate::world::fixed::{TAU, cos, fx, line_points, mul, round, sin};
use crate::world::geo::View;

use super::sprite::{REACH, TENT_SIZE};
use super::{MAX_SKATERS, MAX_TENTS};

#[cfg(test)]
mod tests;

/// A picture pixel: right, then down.
pub type Spot = (i32, i32);

/// The top left of each tent's site from the plot's, in the order the tents are counted: the
/// back row from its middle outward, then the front row. The last tent to stand is the first
/// here. All lie on whole cells of two by four pixels.
const SITES: [Spot; MAX_TENTS] = [
    (20, 0),
    (40, 0),
    (0, 4),
    (60, 4),
    (28, 32),
    (48, 32),
    (8, 28),
    (68, 28),
];
/// How far a tent may stand from its site when that is taken, in the order it is tried.
const NUDGES: [Spot; 9] = [
    (0, 0),
    (-4, 0),
    (4, 0),
    (0, -4),
    (0, 4),
    (-8, 0),
    (8, 0),
    (-8, -4),
    (8, -4),
];
/// How many of `SITES` are the back row, whose doors open on the rink.
const BACK: usize = 4;
/// The pixels the plot takes from its top left, across and down.
const PLOT: (i32, i32) = (84, 50);
/// The rink, from the plot's top left: left, top, right, bottom.
const RINK: (i32, i32, i32, i32) = (0, 16, 83, 27);
/// The doorstep of a tent from its top left: where a skater's feet stand coming out.
const DOORSTEP: Spot = (6, 17);
/// Each skater's round of the rink: the middle from the plot's top left, how far it reaches
/// across and down, and whether it goes the other way about.
const ROUNDS: [(Spot, Spot, bool); MAX_SKATERS] = [
    ((24, 24), (16, 3), false),
    ((60, 24), (16, 3), true),
    ((42, 24), (34, 3), false),
    ((42, 23), (12, 2), true),
    ((46, 24), (28, 3), true),
    ((32, 23), (22, 2), false),
];
/// Parts of a turn a round is worked out at: more than any round has pixels.
const TURN: i32 = 512;
/// Where the middle of the plot lies when nothing is in the way, from the island's anchor.
const USUAL: Spot = (-66, 34);
/// The tents a plot with a free rink must have room for to be taken before one that has room
/// for more but lies farther off.
const ENOUGH: usize = 5;
/// How far from there a plot is looked for, across and down.
const FAR: Spot = (200, 80);
/// The step between the plots looked at: whole cells.
const STEP: Spot = (8, 4);
/// The ice kept free between a tent and the land, the rocks or the harbour works, so that no
/// tent leans on them and none touches the lighthouse's brackets.
const CLEAR: i32 = 3;
/// The ice kept free between two tents, side by side.
const GAP: i32 = 2;

/// The way one skater goes: from the door out to the round, and once about it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Way {
    /// From the doorstep to beside the round's first pixel, a step to a neighbour each.
    pub out: Vec<Spot>,
    /// Once about, ending beside the first.
    pub round: Vec<Spot>,
}

/// The plot in one view.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ground {
    /// The top left of every tent there is room for, in the order they are counted, each with
    /// the number that says its cloth.
    pub tents: Vec<Tent>,
    /// The ways of the skaters there is room for, each with the skater's number.
    pub ways: Vec<(usize, Way)>,
}

/// A tent on the ice: its top left, and the number that says its cloth.
pub type Tent = (Spot, usize);

/// What of the ice is free.
struct Ice<'a> {
    water: &'a Water,
    taken: &'a [Rect],
}

impl Ice<'_> {
    /// Whether nothing is in the box, ends included, nor within `clear` pixels of land.
    fn free(&self, (x0, y0, x1, y1): (i32, i32, i32, i32), clear: i32) -> bool {
        let meets = |r: &Rect| x0 <= r.x1 && x1 >= r.x0 && y0 <= r.y1 && y1 >= r.y0;
        !self.taken.iter().any(meets)
            && !self
                .water
                .covered((x0 - clear, y0 - clear, x1 + clear, y1 + clear))
    }

    /// Whether a tent can stand at `at` beside those of `up`.
    fn holds_tent(&self, at: Spot, up: &[Tent]) -> bool {
        let (w, h) = TENT_SIZE;
        let apart = |t: &Tent| (t.0.0 - at.0).abs() >= w + GAP || (t.0.1 - at.1).abs() >= h;
        up.iter().all(apart) && self.free((at.0, at.1, at.0 + w - 1, at.1 + h - 1), CLEAR)
    }

    /// The tents of the plot at `plot` there is room for, each on its site or beside it.
    fn tents(&self, plot: Spot) -> Vec<Tent> {
        let mut up = Vec::with_capacity(MAX_TENTS);
        for (n, site) in SITES.into_iter().enumerate() {
            let at = NUDGES
                .iter()
                // A front tent keeps off the rink behind it.
                .filter(|nudge| n < BACK || nudge.1 >= 0)
                .map(|&nudge| plus(plus(plot, site), nudge))
                .find(|&at| self.holds_tent(at, &up));
            up.extend(at.map(|at| (at, n)));
        }
        up
    }

    /// Adds the tents that found no place in the plot at `plot`, each as near to its middle as
    /// there is room off the rink. They come after the others, so they are the first to go.
    fn add_strays(&self, up: &mut Vec<Tent>, plot: Spot) {
        let (left, top, right, bottom) = RINK;
        let off_rink = |at: Spot| {
            let (x, y) = (at.0 - plot.0, at.1 - plot.1);
            x > right || x + TENT_SIZE.0 <= left || y > bottom || y + TENT_SIZE.1 <= top
        };
        for n in 0..MAX_TENTS {
            if up.iter().any(|t| t.1 == n) {
                continue;
            }
            let Some(at) = around(plus(plot, SITES[0]))
                .into_iter()
                .find(|&at| off_rink(at) && self.holds_tent(at, up))
            else {
                return;
            };
            up.push((at, n));
        }
    }

    /// Whether the whole rink of the plot at `plot` is free.
    fn holds_rink(&self, plot: Spot) -> bool {
        let (left, top, right, bottom) = RINK;
        self.free(
            (plot.0 + left, plot.1 + top, plot.0 + right, plot.1 + bottom),
            0,
        )
    }

    /// Whether a skater can stand at `at`.
    fn holds(&self, at: Spot) -> bool {
        let (left, up, right, down) = REACH;
        self.free((at.0 - left, at.1 - up, at.0 + right, at.1 + down), 1)
    }
}

/// `a` moved by `b`.
fn plus(a: Spot, b: Spot) -> Spot {
    (a.0 + b.0, a.1 + b.1)
}

impl Ground {
    /// The plot in `view`, on what `water` leaves free of land and the boxes of `taken` of
    /// everything else.
    pub fn find(view: &View, water: &Water, taken: &[Rect]) -> Ground {
        let ice = Ice { water, taken };
        let mut found = (0, Vec::new(), (0, 0));
        for plot in plots(view) {
            let tents = ice.tents(plot);
            let rink = !tents.is_empty() && ice.holds_rink(plot);
            let good = rink && tents.len() >= ENOUGH;
            let worth = 2 * tents.len() + usize::from(rink);
            if good || worth > found.0 {
                found = (worth, tents, plot);
            }
            if good {
                break;
            }
        }
        let (_, mut tents, plot) = found;
        if tents.is_empty() {
            return Ground::default();
        }
        ice.add_strays(&mut tents, plot);
        // The skaters live in the tent that stands to the end. From a front one they would
        // have to pass through its cloth.
        let home = tents.first().filter(|t| t.1 < BACK);
        let ways = home.map_or_else(Vec::new, |home| {
            let door = plus(home.0, DOORSTEP);
            (0..)
                .zip(ROUNDS)
                .map(|(n, round)| (n, way(door, plot, round)))
                .filter(|(_, way)| way.out.iter().chain(&way.round).all(|&p| ice.holds(p)))
                .collect()
        });
        Ground { tents, ways }
    }
}

/// The top left of every plot looked at in `view`, the nearest to the usual place first.
fn plots(view: &View) -> Vec<Spot> {
    let middle = plus((view.w / 2, view.anchor_y), USUAL);
    let whole = |v: i32, step: i32| v - v.rem_euclid(step);
    around((
        whole(middle.0 - PLOT.0 / 2, STEP.0),
        whole(middle.1 - PLOT.1 / 2, STEP.1),
    ))
}

/// The spots up to `FAR` from `first`, `STEP` apart, the nearest first.
fn around(first: Spot) -> Vec<Spot> {
    let (across, down) = (FAR.0 / STEP.0, FAR.1 / STEP.1);
    let mut all: Vec<Spot> = (-down..=down)
        .flat_map(|j| (-across..=across).map(move |i| (i * STEP.0, j * STEP.1)))
        .collect();
    all.sort_by_key(|&(dx, dy)| dx * dx + dy * dy);
    for at in &mut all {
        *at = plus(*at, first);
    }
    all
}

/// The way from `door` about the round `(middle, reach, back)` of the plot at `plot`.
fn way(door: Spot, plot: Spot, (middle, reach, back): (Spot, Spot, bool)) -> Way {
    let middle = plus(plot, middle);
    let mut lap: Vec<Spot> = (0..TURN)
        .map(|i| {
            let turn = TAU * i / TURN;
            let (x, y) = (mul(fx(reach.0), cos(turn)), mul(fx(reach.1), sin(turn)));
            plus(middle, (round(x), round(y)))
        })
        .collect();
    lap.dedup();
    if lap.first() == lap.last() {
        lap.pop();
    }
    if back {
        lap.reverse();
    }
    let far = |p: &Spot| (p.0 - door.0).pow(2) + (p.1 - door.1).pow(2);
    let near = (0..lap.len()).min_by_key(|&i| far(&lap[i])).unwrap_or(0);
    lap.rotate_left(near);
    let mut out = Vec::new();
    if let Some(&start) = lap.first() {
        line_points(door, start, &mut |x, y| out.push((x, y)));
        // The round begins with it.
        out.pop();
    }
    Way { out, round: lap }
}
