//! The ways of the skaters over the ice, and the lanterns that join the tents: curves from
//! tent to tent round the oval, now outside a tent and now inside the next, with a halt before
//! a door here and there. Where something is in the way a skater goes round it from halt to
//! halt, where there is no way to the next tent goes to one beyond it or turns back, and from a
//! tent with no way to any other goes out over the ice about it and home again.
//!
//! Must not know: the time, how a tent or a skater is painted, what takes the places it is told
//! are taken.

use crate::world::extent::Rect;
use crate::world::fixed::{Fx, fx, line_points, mul, round};

use super::MAX_TENTS;
use super::ground::{HALTS, Ice, Spot, Tent, plus};
use super::lane::{Field, Mark, curve, unit};
use super::sprite::REACH;

#[cfg(test)]
mod tests;

/// The doorstep of a tent from its top left: where a skater's feet stand coming out.
const DOORSTEP: Spot = (6, 17);
/// The pixels of a tent no skater passes over: its cloth, its lantern and the post.
const CLOTH: Spot = (16, 16);
/// The middle of a tent from its top left, for the feet of a skater who goes round it.
const MIDDLE: Spot = (8, 11);
/// How far from there a skater passes at most.
const PASS: i32 = 26;
/// The least ice between a tent and a skater who passes it.
const BESIDE: i32 = 3;
/// Steps a skater halts for.
const HALT: usize = 15;
/// Steps from one side of a door to the other, between the two of [`HALTS`].
const ACROSS: usize = 10;
/// Halts after which a skater halts and turns in the same order again.
const ORDER: usize = 6;
/// The lengths a first halt can have, in halts.
const FIRST: usize = 3;
/// How many manners there are of going about a round.
pub const MANNERS: usize = 2 * ORDER * FIRST;
/// The ice between two lanterns, in pixels along the oval.
const LIGHTS: usize = 14;
/// How far from the middle of a tent's foot the lanterns keep, across and down.
const OFF: Spot = (13, 17);
/// The middle of a tent's foot from its top left.
const FOOT: Spot = (8, 14);

/// The two ways round the oval: 0 clockwise, 1 the other way.
type Turn = usize;

/// Where a skater is, from which the ways on follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stand {
    /// Before the door of the tent of this place, to go this way round or the other.
    Door(usize, Turn),
    /// Passing the tent of this place, going this way round.
    Pass(usize, Turn),
}

/// The place a curve leads to, and its spots after the first, a step to a neighbour each.
type Leg = (usize, Vec<Spot>);

/// Every place a skater can be at.
const STANDS: usize = 4 * MAX_TENTS;

impl Stand {
    /// Its number among [`STANDS`].
    fn index(self) -> usize {
        match self {
            Stand::Door(n, turn) => 2 * n + turn,
            Stand::Pass(n, turn) => 2 * (n + MAX_TENTS) + turn,
        }
    }

    /// The stand of number `i`.
    fn of(i: usize) -> Stand {
        let (n, turn) = (i / 2, i % 2);
        if n < MAX_TENTS {
            Stand::Door(n, turn)
        } else {
            Stand::Pass(n - MAX_TENTS, turn)
        }
    }

    /// Whether a skater halts there.
    fn halts(self) -> bool {
        matches!(self, Stand::Door(..))
    }

    /// The place and the way round.
    fn place(self) -> (usize, Turn) {
        match self {
            Stand::Door(n, turn) | Stand::Pass(n, turn) => (n, turn),
        }
    }
}

/// All the curves there are over the ice.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ways {
    /// The doorstep of the tent of each place.
    steps: [Option<Spot>; MAX_TENTS],
    /// From each stand on to passing the next tent that can be reached and to its door.
    legs: Vec<[Option<Leg>; 2]>,
}

/// The place after `n` going `turn` that has a tent in `at`, not `n` itself.
fn next(at: &[Option<Spot>], n: usize, turn: Turn) -> Option<usize> {
    after(at, n, turn).next()
}

/// The places after `n` going `turn` that have a tent in `at`, the nearest first.
fn after(at: &[Option<Spot>], n: usize, turn: Turn) -> impl Iterator<Item = usize> {
    let on = move |far| {
        if turn == 0 {
            n + far
        } else {
            n + MAX_TENTS - far
        }
    };
    let all = (1..MAX_TENTS).map(move |far| on(far) % MAX_TENTS);
    all.filter(|&k| at[k].is_some())
}

/// The places a visit starts from and ends at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doors {
    /// The places, in the order the skaters come out of them.
    pub up: Vec<usize>,
    /// The steps from each stand to the nearest of their doors, none where there is no way.
    homes: Vec<Option<usize>>,
}

impl Ways {
    /// The curves between `tents` over what `ice` leaves free.
    pub fn find(ice: Ice, tents: &[Tent]) -> Ways {
        let cloth: Vec<Rect> = tents.iter().map(|t| cloth(t.0)).collect();
        let clear = |at: Spot| {
            let (left, up, right, down) = REACH;
            let on = |r: &Rect| {
                let across = at.0 + right >= r.x0 && at.0 - left <= r.x1;
                across && at.1 + down >= r.y0 && at.1 - up <= r.y1
            };
            !cloth.iter().any(on) && ice.holds(at)
        };
        let mut at = [None; MAX_TENTS];
        let calls =
            |t: &&Tent| (HALTS[0].0..=HALTS[1].0).all(|x| clear(plus(t.0, (x, HALTS[0].1))));
        for &(spot, n) in tents.iter().filter(calls) {
            at[n] = Some(spot);
        }
        let mut field = Field::new(&clear);
        let passes: Vec<[Option<Mark>; 2]> = (0..MAX_TENTS)
            .map(|n| [0, 1].map(|turn| pass(&at, n, turn, &clear)))
            .collect();
        let halt = |n: usize, turn: Turn| at[n].map(|a| (plus(a, HALTS[turn]), (0, 0)));
        let legs = (0..STANDS).map(Stand::of).map(|stand| {
            let (n, turn) = stand.place();
            let from = match stand {
                Stand::Door(..) => halt(n, turn),
                Stand::Pass(..) => passes[n][turn],
            };
            let mut legs = |on: usize| {
                let ends = from.zip(halt(on, turn))?;
                if field.apart(ends.0.0, ends.1.0) {
                    return None;
                }
                let [by, mut to] = [passes[on][turn], halt(on, turn)]
                    .map(|to| from.zip(to).and_then(|(a, b)| curve(a, b, &clear)));
                // Only from halt to halt: past a tent it would turn off sharply.
                if to.is_none() && stand.halts() {
                    to = field.detour(ends.0.0, ends.1.0);
                }
                let any = by.is_some() || to.is_some();
                any.then(|| [by, to].map(|leg| Some((on, leg?))))
            };
            // Where none leads to the next tent, one may lead to a tent beyond it.
            let on = after(&at, n, turn).find_map(&mut legs);
            on.unwrap_or([None, None])
        });
        let mut legs: Vec<[Option<Leg>; 2]> = legs.collect();
        // A tent that has no way to another: out over its own ice and back.
        for n in (0..MAX_TENTS).filter(|&n| at[n].is_some()) {
            let doors = [0, 1].map(|turn| Stand::Door(n, turn).index());
            if doors.iter().any(|&i| legs[i].iter().any(Option::is_some)) {
                continue;
            }
            for (i, turn) in doors.into_iter().zip([0, 1]) {
                let way = halt(n, turn).and_then(|from| field.outing(from.0));
                legs[i][1] = way.map(|way| (n, way));
            }
        }
        Ways {
            legs,
            steps: at.map(|a| a.map(|a| plus(a, DOORSTEP))),
        }
    }

    /// The steps from each stand to the nearest door of a place `up` holds, none where there is
    /// no way.
    fn homes(&self, up: &[usize]) -> Vec<Option<usize>> {
        let mut far: Vec<Option<usize>> = (0..STANDS)
            .map(|i| match Stand::of(i) {
                Stand::Door(n, _) if up.contains(&n) => Some(0),
                _ => None,
            })
            .collect();
        // A way home passes every stand at most once.
        for _ in 0..STANDS {
            let mut changed = false;
            for i in 0..STANDS {
                let on = self.onward(Stand::of(i));
                let least = on
                    .filter_map(|on| Some(far[on.to.index()]? + on.cost()))
                    .min();
                if least.is_some_and(|l| far[i].is_none_or(|f| l < f)) {
                    far[i] = least;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        far
    }

    /// The ways on from `stand`: going on as it does, and from a door also back.
    fn onward(&self, stand: Stand) -> impl Iterator<Item = Onward<'_>> {
        let (n, turn) = stand.place();
        let back = stand.halts().then_some(Stand::Door(n, 1 - turn));
        [Some(stand), back]
            .into_iter()
            .flatten()
            .flat_map(move |from| {
                let (_, turn) = from.place();
                let legs = self.legs.get(from.index());
                let to = [Stand::Pass, Stand::Door];
                let legs = to.into_iter().zip(legs.into_iter().flatten());
                legs.filter_map(move |(to, leg)| {
                    let (on, spots) = leg.as_ref()?;
                    Some(Onward {
                        to: to(*on, turn),
                        turned: from != stand,
                        spots,
                    })
                })
            })
    }

    /// Where skater `who` is at each step of visit number `visit`, which lasts `steps`, while
    /// the tents of `doors` stand: out of the door of one, from place to place with halts, and
    /// in at one of their doors again. Empty where there is no way to go. In each `manner` of
    /// [`MANNERS`] the skater halts and turns at other tents, sets out the other way about or
    /// makes a longer first halt; 0 is the usual one.
    pub fn round(
        &self,
        (who, manner): (usize, usize),
        doors: &Doors,
        visit: usize,
        steps: usize,
    ) -> Vec<Spot> {
        let Doors { up, homes } = doors;
        let Some(&home) = up.get((who + visit) % up.len().max(1)) else {
            return Vec::new();
        };
        let (order, about) = (manner % ORDER, manner / ORDER);
        // Two who start across from each other go the same way about, so that they stay apart.
        let turn = (if up.len() == 1 { who } else { who / 2 } + about) % 2;
        let mut rest = HALT * (1 + about / 2);
        let mut at = Stand::Door(home, turn);
        let mut out = self.doorway(at);
        let inside = out.len();
        let (mut passed, mut halts, mut turns) = (0, who + order, false);
        loop {
            let ways = self.onward(at).filter(|on| {
                let left = steps.checked_sub(out.len() + on.cost() + inside);
                let home = homes.get(on.to.index()).copied().flatten();
                home.zip(left).is_some_and(|(home, left)| home <= left)
            });
            let next = ways.min_by_key(|on| {
                let calls = passed > halts % 2 && up.contains(&on.to.place().0);
                (on.turned != turns, on.to.halts() != calls)
            });
            let Some(on) = next else { break };
            if on.turned {
                let across = self.doorway(Stand::Door(at.place().0, on.to.place().1));
                let ends = out.last().copied().zip(across.last().copied());
                if let Some((from, to)) = ends {
                    out.pop();
                    line_points(from, to, &mut |x, y| out.push((x, y)));
                }
            }
            out.extend(on.spots);
            (at, passed, turns) = (on.to, passed + 1, false);
            if let (true, Some(&spot)) = (at.halts(), on.spots.last()) {
                out.extend(std::iter::repeat_n(spot, rest));
                rest = HALT;
                (halts, passed) = (halts + 1, 0);
                turns = halts.is_multiple_of(3);
            }
        }
        if out.len() == inside {
            return Vec::new();
        }
        let door = self.steps.get(at.place().0).copied().flatten();
        if let Some((&from, door)) = out.last().zip(door) {
            out.pop();
            line_points(from, door, &mut |x, y| out.push((x, y)));
        }
        out
    }

    /// Those of the places `up` that have a way out of their door.
    pub fn open(&self, mut up: Vec<usize>) -> Doors {
        up.retain(|&n| self.onward(Stand::Door(n, 0)).next().is_some());
        let homes = self.homes(&up);
        Doors { up, homes }
    }

    /// From the doorstep to the halt before the door of `stand`.
    fn doorway(&self, stand: Stand) -> Vec<Spot> {
        let mut out = Vec::new();
        let (n, turn) = stand.place();
        if let Some(step) = self.steps[n] {
            let halt = plus(HALTS[turn], (-DOORSTEP.0, -DOORSTEP.1));
            line_points(step, plus(step, halt), &mut |x, y| out.push((x, y)));
        }
        out
    }
}

/// A way on from a stand.
struct Onward<'a> {
    /// Where it leads.
    to: Stand,
    /// Whether it is back the way the skater came.
    turned: bool,
    /// The spots after the first.
    spots: &'a Vec<Spot>,
}

impl Onward<'_> {
    /// The steps it takes, with the halt at its end, and first across to the other side of the
    /// door for one who turns.
    fn cost(&self) -> usize {
        let halt = if self.to.halts() { HALT } else { 0 };
        let across = if self.turned { ACROSS } else { 0 };
        self.spots.len() + halt + across
    }
}

/// Where the lanterns stand that join `tents` round the oval, on what `ice` leaves free.
pub fn lights(ice: Ice, tents: &[Tent]) -> Vec<Spot> {
    let mut at = [None; MAX_TENTS];
    for &(spot, n) in tents {
        at[n] = Some(plus(spot, FOOT));
    }
    let mark = |n: usize| Some((at[n]?, along(&at, n, 0)?));
    let stretch = |n: usize| {
        let (a, b) = (mark(n)?, mark(next(&at, n, 0)?)?);
        let mut way = curve(a, b, &|_| true)?;
        way.retain(|p| {
            let off = |t: Spot| (p.0 - t.0).abs() >= OFF.0 || (p.1 - t.1).abs() >= OFF.1;
            off(a.0) && off(b.0)
        });
        Some(way)
    };
    let mut out = Vec::new();
    for way in (0..MAX_TENTS).filter_map(stretch) {
        let last = way.len().saturating_sub(1);
        let gaps = (last / LIGHTS).max(1);
        let spots = (0..=gaps).filter_map(|i| way.get(i * last / gaps).copied());
        out.extend(spots.filter(|&p| ice.holds_light(p)));
    }
    out
}

/// Where the oval heads at the tent of place `n` of `at`, for one going `turn`.
fn along(at: &[Option<Spot>], n: usize, turn: Turn) -> Option<(Fx, Fx)> {
    let beside = |turn| next(at, n, turn).and_then(|k| at[k]);
    let (on, from) = (beside(turn)?, beside(1 - turn)?);
    Some(unit((on.0 - from.0, on.1 - from.1)))
}

/// The pixels of the tent at `at` no skater passes over.
fn cloth(at: Spot) -> Rect {
    Rect {
        x0: at.0,
        y0: at.1,
        x1: at.0 + CLOTH.0 - 1,
        y1: at.1 + CLOTH.1 - 1,
    }
}

/// Where a skater going `turn` passes the tent of place `n` of `at`: outside it at every other
/// place and inside at those between, or on the other side where that is not `clear`. One who
/// goes the other way passes on the other side.
fn pass(at: &[Option<Spot>], n: usize, turn: Turn, clear: &impl Fn(Spot) -> bool) -> Option<Mark> {
    let own = at[n]?;
    let heading = along(at, n, turn)?;
    let cloth = cloth(own);
    let grown = Rect {
        x0: cloth.x0 - BESIDE - REACH.2,
        y0: cloth.y0 - BESIDE - REACH.3,
        x1: cloth.x1 + BESIDE + REACH.0,
        y1: cloth.y1 + BESIDE + REACH.1,
    };
    let middle = plus(own, MIDDLE);
    // The outside lies left of one who goes clockwise and right of the other.
    let out = if turn == 0 {
        heading
    } else {
        (-heading.0, -heading.1)
    };
    let out = (out.1, -out.0);
    let sides = if (n + turn).is_multiple_of(2) {
        [1, -1]
    } else {
        [-1, 1]
    };
    sides.into_iter().find_map(|side| {
        let spot = (0..PASS).map(|far| {
            let by = |v: Fx| round(mul(v, fx(side * far)));
            plus(middle, (by(out.0), by(out.1)))
        });
        let mut spot = spot.skip_while(|p| {
            (grown.x0..=grown.x1).contains(&p.0) && (grown.y0..=grown.y1).contains(&p.1)
        });
        spot.next().filter(|&p| clear(p)).map(|p| (p, heading))
    })
}
