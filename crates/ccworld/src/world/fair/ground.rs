//! Where the fair stands: eight places evenly round an oval that takes in the whole frozen
//! harbour, the island in its middle, each tent on its place or as near to it as there is room.
//! The whole is worked out for all eight tents, so none moves when another comes down.
//!
//! Must not know: how many tents are up, the time, how a tent or a skater is painted, what
//! takes the places it is told are taken.

use crate::world::dory::Water;
use crate::world::extent::Rect;
use crate::world::fixed::{TAU, cos, fx, hypot, mul, round, sin};
use crate::world::geo::View;

use super::MAX_TENTS;
use super::sprite::{LIGHT, REACH, TENT_SIZE};

#[cfg(test)]
mod tests;

/// A picture pixel: right, then down.
pub type Spot = (i32, i32);

/// A tent on the ice: its top left, and the number of its place round the oval, which also
/// says its cloth.
pub type Tent = (Spot, usize);

/// The places in the order their tents are counted: the last tent to stand is the first here.
/// Each new one stands across from the one before it or halfway between two, so that two, four
/// and eight are evenly round the oval again.
const ORDER: [usize; MAX_TENTS] = [0, 4, 2, 6, 1, 5, 3, 7];
/// The most the oval reaches from its middle, across and down: in a window with room for more
/// the tents would be too far apart to be seen as one ring.
const WIDEST: Spot = (440, 230);
/// The ice kept free between a tent on the oval and the edge of the sea.
const EDGE: i32 = 6;
/// The sizes of oval that are tried, in sixteenths of the widest.
const SIZES: [i32; 4] = [16, 15, 14, 13];
/// How far the first place lies clockwise from the oval's lowest point, in eighths of the way
/// from one place to the next, in the order they are tried. At the first no tent stands
/// straight above or below the island, where the ships ride at anchor.
const TURNS: [i32; 5] = [4, 2, 6, 0, 1];
/// What it is worth to stay with an oval tried earlier, in the pixels squared that the tents
/// may be off their places in all: a ship that ties up is to move the tent it meets, and not
/// turn the whole ring.
const STAY: i32 = 1_000;
/// What a tent that found no place costs, in the same measure.
const MISSING: i32 = 100_000;
/// How far from its place a tent may stand, across and down.
const FAR: Spot = (96, 60);
/// The step between the spots tried: whole cells.
const STEP: Spot = (2, 4);
/// The ice kept free between a tent and the land, the rocks or the harbour works, so that no
/// tent leans on them and none touches the lighthouse's brackets.
const CLEAR: i32 = 3;
/// The least ice between two tents, side by side or one above the other.
const APART: i32 = 14;
/// The same where there is no other room for one.
const TIGHT: i32 = 4;
/// The ice before a tent that is kept free with it, so that a skater can stand there.
const PORCH: i32 = 6;
/// Points the oval is measured at.
const POINTS: i32 = 512;

/// What of the ice is free.
#[derive(Clone, Copy)]
pub struct Ice<'a> {
    /// The land and the harbour works.
    pub water: &'a Water,
    /// What else is in the way.
    pub taken: &'a [Rect],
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

    /// Whether a tent can stand at `at` beside those of `up`: with its porch, or `tight`.
    fn holds_tent(&self, at: Spot, up: &[Tent], tight: bool) -> bool {
        let (w, h) = TENT_SIZE;
        let (apart, porch) = if tight { (TIGHT, 0) } else { (APART, PORCH) };
        let (across, down) = (w + apart, h + apart);
        let apart = |t: &Tent| (t.0.0 - at.0).abs() >= across || (t.0.1 - at.1).abs() >= down;
        up.iter().all(apart) && self.free((at.0, at.1, at.0 + w - 1, at.1 + h - 1 + porch), CLEAR)
    }

    /// Whether a lantern can stand at `at`.
    pub fn holds_light(&self, at: Spot) -> bool {
        let (left, up, right, down) = LIGHT;
        self.free((at.0 - left, at.1 - up, at.0 + right, at.1 + down), 1)
    }

    /// Whether a skater can stand at `at`.
    pub fn holds(&self, at: Spot) -> bool {
        let (left, up, right, down) = REACH;
        self.free((at.0 - left, at.1 - up, at.0 + right, at.1 + down), 1)
    }
}

/// `a` moved by `b`.
pub fn plus(a: Spot, b: Spot) -> Spot {
    (a.0 + b.0, a.1 + b.1)
}

/// The tents in `view`, in the order they are counted, on what `ice` leaves free: of the ovals
/// tried the one whose tents stand nearest to their places.
pub fn tents(view: &View, ice: Ice) -> Vec<Tent> {
    let near = around();
    let mut best = (i32::MAX, Vec::new());
    let ovals = SIZES.into_iter().flat_map(|s| TURNS.map(|t| (s, t)));
    for (tried, (size, turn)) in (0..).zip(ovals) {
        let places = places(view, size, turn);
        let mut off = STAY * tried;
        let mut up = Vec::with_capacity(MAX_TENTS);
        for n in ORDER {
            let spot = [false, true].into_iter().find_map(|tight| {
                near.iter().find_map(|&(by, far)| {
                    let at = plus(places[n], by);
                    ice.holds_tent(at, &up, tight).then_some((at, far))
                })
            });
            off += spot.map_or(MISSING, |s| s.1);
            up.extend(spot.map(|(at, _)| (at, n)));
        }
        if off < best.0 {
            best = (off, up);
        }
    }
    best.1
}

/// The top left of the tent of each place in `view`, evenly round the oval of `size` sixteenths
/// of the widest and clockwise from its lowest point, turned by `turn` eighths of a gap. All
/// lie on whole cells of two by four pixels.
fn places(view: &View, size: i32, turn: i32) -> [Spot; MAX_TENTS] {
    let (top, bottom) = (view.hz + 2, view.bottom - 3);
    let middle = (view.w / 2, i32::midpoint(top, bottom));
    let (across, down) = (TENT_SIZE.0, TENT_SIZE.1 + PORCH);
    let reach = (
        (middle.0 - EDGE - across / 2).min(WIDEST.0) * size / 16,
        ((bottom - top) / 2 - CLEAR - down / 2).min(WIDEST.1) * size / 16,
    );
    let point = |i: i32| {
        let turn = TAU * i / POINTS;
        (-mul(fx(reach.0), sin(turn)), mul(fx(reach.1), cos(turn)))
    };
    let step = |i: i32| {
        let (a, b) = (point(i), point(i + 1));
        hypot(b.0 - a.0, b.1 - a.1)
    };
    let whole_way: i32 = (0..POINTS).map(step).sum();
    let gap = whole_way / 8;
    let (mut part, mut walked) = (0, 0);
    let whole = |v: i32, step: i32| v - v.rem_euclid(step);
    std::array::from_fn(|n| {
        let to = gap * i32::try_from(n).unwrap_or(0) + gap * turn / 8;
        while walked < to {
            walked += step(part);
            part += 1;
        }
        let (x, y) = point(part);
        let at = (
            middle.0 + round(x) - across / 2,
            middle.1 + round(y) - down / 2,
        );
        (whole(at.0, STEP.0), whole(at.1, STEP.1))
    })
}

/// How a tent may stand off its place, up to `FAR`, the nearest first, each with how far that
/// is, squared.
fn around() -> Vec<(Spot, i32)> {
    let (across, down) = (FAR.0 / STEP.0, FAR.1 / STEP.1);
    let mut all: Vec<(Spot, i32)> = (-down..=down)
        .flat_map(|j| (-across..=across).map(move |i| (i * STEP.0, j * STEP.1)))
        .map(|by| (by, by.0 * by.0 + by.1 * by.1))
        .collect();
    all.sort_by_key(|a| a.1);
    all
}
