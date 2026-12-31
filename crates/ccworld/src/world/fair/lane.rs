//! The shapes of the ways over the ice: a curve between two points that is tried in many
//! shapes, the one that swings the least first, and where none is clear a way round what lies
//! between, over a net of knots, with its corners cut off.
//!
//! Must not know: tents, skaters, the time; what is clear it is told point by point.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};

use crate::world::fixed::{Fx, div, fx, hypot, line_points, mul, round};

use super::ground::{Spot, plus};

#[cfg(test)]
mod tests;

/// Parts a curve is drawn in.
const PARTS: i32 = 24;
/// How far to the side a curve may swing at each of its two bends, in sixths of its length.
const SWINGS: i32 = 3;
/// Pixels between two knots of the field: the wide net is much quicker, and the narrow one finds
/// the gaps it misses.
const KNOTS: [i32; 2] = [4, 2];
/// How far past the two ends of a way round something it may go.
const ROUND: i32 = 90;

/// The knots of a piece of ice from which on it is taken to be all of the ice.
const LARGE: usize = 8_000;

/// How far from where it begins an outing goes at most.
const OUT: i32 = 60;
/// How far from there the nearer of its two turning points is at least.
const LEAST: i32 = 16;

/// The ways from a knot to the next on its right, left, below and above.
const SIDES: [Spot; 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
/// How often the corners of a way round something are cut off.
const CUTS: usize = 4;

/// A point of a curve and where it heads there, a length of 1; or of no length for a halt,
/// which is left and reached any way but through what stands above it.
pub type Mark = (Spot, (Fx, Fx));

/// `v` made a length of 1; none for no length.
pub fn unit(v: Spot) -> (Fx, Fx) {
    let (x, y) = (fx(v.0), fx(v.1));
    let long = hypot(x, y);
    (div(x, long), div(y, long))
}

/// The spots after the first of the lines through `corners`, a step to a neighbour each.
fn drawn(corners: &[Spot]) -> Vec<Spot> {
    let mut out = Vec::new();
    for pair in corners.windows(2) {
        let from = pair[0];
        line_points(from, pair[1], &mut |x, y| {
            if (x, y) != from {
                out.push((x, y));
            }
        });
    }
    out
}

/// The spots after the first of a curve from `from` to `to`, all `clear`: of the shapes there
/// are the one that swings the least.
pub fn curve(from: Mark, to: Mark, clear: &impl Fn(Spot) -> bool) -> Option<Vec<Spot>> {
    let across = (to.0.0 - from.0.0, to.0.1 - from.0.1);
    let long = hypot(fx(across.0), fx(across.1));
    let straight = unit(across);
    // Out of a halt a skater never goes up into the tent, nor comes down out of one.
    let headed = |mark: Mark, free: (Fx, Fx)| if mark.1 == (0, 0) { free } else { mark.1 };
    let out = headed(from, (straight.0, straight.1.max(0)));
    let home = headed(to, (straight.0, straight.1.min(0)));
    // The point that draws the curve to it at the end `at`, `swing` to the side.
    let bend = |at: Spot, heading: (Fx, Fx), swing: i32| {
        let by = long * swing / 6;
        (
            fx(at.0) + mul(heading.0, long) * 2 / 5 + mul(straight.1, by),
            fx(at.1) + mul(heading.1, long) * 2 / 5 - mul(straight.0, by),
        )
    };
    let mut swings: Vec<(i32, i32)> = (-SWINGS..=SWINGS)
        .flat_map(|first| (-SWINGS..=SWINGS).map(move |second| (first, second)))
        .collect();
    swings.sort_by_key(|(first, second)| first * first + second * second + (first - second).abs());
    swings.into_iter().find_map(|(first, second)| {
        let bends = [
            bend(from.0, out, first),
            bend(to.0, (-home.0, -home.1), second),
        ];
        let corners: Vec<Spot> = (0..=PARTS).map(|t| bent(from.0, bends, to.0, t)).collect();
        // The corners first: most shapes that are not clear end there.
        let spots = || drawn(&corners);
        let all = |spots: &[Spot]| spots.iter().all(|&p| clear(p));
        all(&corners).then(spots).filter(|s| all(s))
    })
}

/// The point `t` parts along the curve from `from` to `to` that `bends` draw to them.
fn bent(from: Spot, bends: [(Fx, Fx); 2], to: Spot, t: i32) -> Spot {
    let left = PARTS - t;
    let weights = [
        left * left * left,
        3 * left * left * t,
        3 * left * t * t,
        t * t * t,
    ];
    let mix = |along: [Fx; 4]| {
        let parts = along.iter().zip(weights);
        let sum: i64 = parts.map(|(&v, w)| i64::from(v) * i64::from(w)).sum();
        round(Fx::try_from(sum / i64::from(PARTS.pow(3))).unwrap_or(0))
    };
    let [first, second] = bends;
    (
        mix([fx(from.0), first.0, second.0, fx(to.0)]),
        mix([fx(from.1), first.1, second.1, fx(to.1)]),
    )
}

/// A piece of the ice, as the knots of the narrow net on it.
struct Piece {
    knots: HashSet<Spot>,
    /// Whether these are all it has, so that no way leads off it.
    whole: bool,
}

/// The ice as a net of knots, for the ways no curve takes, with what was found out of it.
pub struct Field<'a, F> {
    clear: &'a F,
    known: HashMap<Spot, bool>,
    pieces: Vec<Piece>,
}

impl<'a, F: Fn(Spot) -> bool> Field<'a, F> {
    /// The net over what is `clear`.
    pub fn new(clear: &'a F) -> Self {
        Field {
            clear,
            known: HashMap::new(),
            pieces: Vec::new(),
        }
    }

    /// Whether a skater can stand at the knot.
    fn open(&mut self, at: Spot) -> bool {
        let clear = self.clear;
        *self.known.entry(at).or_insert_with(|| clear(at))
    }

    /// The spots after the first of a short way from `from` to `to` round what lies between.
    pub fn detour(&mut self, from: Spot, to: Spot) -> Option<Vec<Spot>> {
        let corners = self.corners(from, to)?;
        self.smooth(corners)
    }

    /// The spots after the first of a way out from `from` over the ice about it and back.
    pub fn outing(&mut self, from: Spot) -> Option<Vec<Spot>> {
        let start = self.explore(from)?;
        let far = |a: Spot, b: Spot| (a.0 - b.0).pow(2) + (a.1 - b.1).pow(2);
        let ice = self.pieces.iter().find(|p| p.knots.contains(&start))?;
        let about = || {
            let knots = ice.knots.iter().copied();
            knots.filter(|&k| far(k, from) <= OUT * OUT)
        };
        // The knots come in any order, so the spot itself decides between two as far.
        let first = about().max_by_key(|&k| (far(k, from), k))?;
        let second = about().max_by_key(|&k| (far(k, from).min(far(k, first)), k))?;
        if far(second, from) < LEAST * LEAST {
            return None;
        }
        let mut corners = self.corners(from, first)?;
        for (a, b) in [(first, second), (second, from)] {
            corners.extend(self.corners(a, b)?.into_iter().skip(1));
        }
        self.smooth(corners)
    }

    /// The corners of a short way from `from` to `to`, the two with them.
    fn corners(&mut self, from: Spot, to: Spot) -> Option<Vec<Spot>> {
        let [wide, narrow] = KNOTS;
        let mut knots = self.knots(wide, from, to);
        if knots.is_none() {
            self.explore(from);
            self.explore(to);
            if !self.apart(from, to) {
                knots = self.knots(narrow, from, to);
            }
        }
        Some(self.pull(&knots?))
    }

    /// The way through `corners` with each of them cut off as often as it can be.
    fn smooth(&self, mut corners: Vec<Spot>) -> Option<Vec<Spot>> {
        let mut way = self.along(&corners)?;
        for _ in 0..CUTS {
            corners = Self::rounded(&corners);
            // A cut corner may lie a pixel off the line it was on.
            let Some(cut) = self.along(&corners) else {
                break;
            };
            way = cut;
        }
        Some(way)
    }

    /// The way through `corners`, if all of it is clear.
    fn along(&self, corners: &[Spot]) -> Option<Vec<Spot>> {
        let way = drawn(corners);
        way.iter().all(|&p| (self.clear)(p)).then_some(way)
    }

    /// Whether a skater can go straight from `a` to `b`.
    fn sees(&self, a: Spot, b: Spot) -> bool {
        let mut all = true;
        line_points(a, b, &mut |x, y| all = all && (self.clear)((x, y)));
        all
    }

    /// The knot nearest to `p`, of those with `net` pixels from one to the next, that `sees`
    /// says can be reached.
    fn near(net: i32, p: Spot, sees: impl Fn(Spot) -> bool) -> Option<Spot> {
        let first = (p.0 - p.0.rem_euclid(net), p.1 - p.1.rem_euclid(net));
        let by = [(0, 0), (net, 0), (0, net), (net, net)];
        by.map(|by| plus(first, by)).into_iter().find(|&k| sees(k))
    }

    /// The knots a step from `at` on the net, those straight on from it first. None is past the
    /// corner of anything: what is in the way of a skater is wider than a step, so nothing lies
    /// between two of them either.
    fn onward(&mut self, net: i32, at: Spot) -> [Option<Spot>; 8] {
        let step = |(x, y): Spot| (at.0 + x * net, at.1 + y * net);
        let mut sides = [None; 4];
        for (side, by) in sides.iter_mut().zip(SIDES) {
            *side = Some(step(by)).filter(|&p| self.open(p));
        }
        let [right, left, down, up] = sides;
        let mut corner = |a: Option<Spot>, b: Option<Spot>| {
            let p = (a?.0, b?.1);
            self.open(p).then_some(p)
        };
        let corners = [
            corner(right, down),
            corner(left, down),
            corner(right, up),
            corner(left, up),
        ];
        let [a, b, c, d] = corners;
        [right, left, down, up, a, b, c, d]
    }

    /// Whether `a` and `b` are known to be on two pieces of ice with no way between them.
    pub fn apart(&self, a: Spot, b: Spot) -> bool {
        let [a, b] = [a, b].map(|p| Self::near(KNOTS[1], p, |k| self.sees(p, k)));
        let on = |piece: &Piece, p: Option<Spot>| p.is_some_and(|p| piece.knots.contains(&p));
        let mut pieces = self.pieces.iter().filter(|piece| piece.whole);
        pieces.any(|piece| on(piece, a) != on(piece, b))
    }

    /// Finds the piece of ice that `from` is on, or as much of it as [`LARGE`] allows, and
    /// returns the knot of it beside `from`.
    fn explore(&mut self, from: Spot) -> Option<Spot> {
        let net = KNOTS[1];
        let start = Self::near(net, from, |k| self.sees(from, k))?;
        if self.pieces.iter().any(|p| p.knots.contains(&start)) {
            return Some(start);
        }
        let mut knots = HashSet::from([start]);
        let mut left = VecDeque::from([start]);
        while let Some(at) = left.pop_front().filter(|_| knots.len() < LARGE) {
            // Where there is a way to a corner, there is one by a side of it.
            for (x, y) in SIDES {
                let on = (at.0 + x * net, at.1 + y * net);
                if self.open(on) && knots.insert(on) {
                    left.push_back(on);
                }
            }
        }
        let whole = knots.len() < LARGE;
        self.pieces.push(Piece { knots, whole });
        Some(start)
    }

    /// The knots of the shortest way over the net with `net` pixels from knot to knot, the two
    /// ends with them.
    fn knots(&mut self, net: i32, from: Spot, to: Spot) -> Option<Vec<Spot>> {
        // A line and the same one drawn back may lie a pixel apart.
        let start = Self::near(net, from, |k| self.sees(from, k))?;
        let end = Self::near(net, to, |k| self.sees(k, to))?;
        let x = from.0.min(to.0) - ROUND..=from.0.max(to.0) + ROUND;
        let y = from.1.min(to.1) - ROUND..=from.1.max(to.1) + ROUND;
        let left = |p: Spot| {
            let (dx, dy) = ((p.0 - end.0).abs(), (p.1 - end.1).abs());
            10 * dx.max(dy) + 4 * dx.min(dy)
        };
        let mut came: HashMap<Spot, (i32, Spot)> = HashMap::from([(start, (0, start))]);
        let mut heap = BinaryHeap::from([Reverse((left(start), start))]);
        while let Some(Reverse((sum, at))) = heap.pop() {
            if at == end {
                let mut out = vec![to, at];
                let mut p = at;
                while p != start {
                    p = came.get(&p)?.1;
                    out.push(p);
                }
                out.push(from);
                out.reverse();
                return Some(out);
            }
            let walked = came.get(&at)?.0;
            if sum > walked + left(at) {
                continue;
            }
            for on in self.onward(net, at).into_iter().flatten() {
                let slant = on.0 != at.0 && on.1 != at.1;
                let far = walked + net * if slant { 14 } else { 10 };
                let better = came.get(&on).is_none_or(|c| far < c.0);
                if better && x.contains(&on.0) && y.contains(&on.1) {
                    came.insert(on, (far, at));
                    heap.push(Reverse((far + left(on), on)));
                }
            }
        }
        None
    }

    /// `pts` without the corners whose neighbours see each other.
    fn pull(&self, pts: &[Spot]) -> Vec<Spot> {
        let mut out: Vec<Spot> = pts.iter().take(1).copied().collect();
        for pair in pts.windows(2).skip(1) {
            let from = out.last().copied().unwrap_or(pair[0]);
            if !self.sees(from, pair[1]) {
                out.push(pair[0]);
            }
        }
        out.extend(pts.last());
        out
    }

    /// `pts` with each corner cut off a quarter of the way from it.
    fn rounded(pts: &[Spot]) -> Vec<Spot> {
        let mut out: Vec<Spot> = pts.iter().take(1).copied().collect();
        for three in pts.windows(3) {
            let cut = |to: Spot| {
                let c = three[1];
                (c.0 + (to.0 - c.0) / 4, c.1 + (to.1 - c.1) / 4)
            };
            out.extend([cut(three[0]), cut(three[2])]);
        }
        out.extend(pts.last());
        out
    }
}
