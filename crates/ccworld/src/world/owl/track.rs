//! Where an owl flies, as three legs of one track round the lighthouse. The way down leaves
//! the air over the roof, goes once round the tower and opens out, within that one turn, into
//! the circle round the island. The circle lies low, as flat as the island, with the tower at
//! its middle, so its far half passes behind the tower. The way home leaves the circle and
//! goes once round the tower, closing in as it climbs, and ends in the air over the roof.
//! Every leg turns the same way, counter-clockwise on screen. Each way is one turn and no
//! more: with more an owl takes long to come home and is hard to follow.
//!
//! Must not know: how many owls there are, when one leaves, what an owl looks like.

use super::tower::Tower;
use crate::world::fixed::{Fx, cos, sin};
use crate::world::geo::{BODY, View};

/// One turn, in 1/65536 radians.
pub const TURN: i64 = 411_648;
/// How far over the roof's peak the way down begins and the way home ends, in pixels: room for the lantern to rise clear of the roof.
pub const LIFT: i64 = 6;
/// The circle's half width and half height, in pixels. The island's body is 31 by 12, so the
/// owls ring its shore; rounder than the island (0.49 against 0.38) so the near half passes
/// under the keeper's label (decision 0070), raised wings and all.
const CIRCLE: (i64, i64) = (37, 18);
/// How far above the middle of the island the circle's middle lies: with it the near half
/// clears the label and the far half crosses the tower two thirds of the way up.
const CIRCLE_RISE: i64 = 0;
/// The half sizes the way down has grown to after `REACH`, from which it opens out: wide, as
/// a glide is.
const WIDE: (i64, i64) = (11, 4);
/// The half sizes the way home has closed in to before the last `REACH`: tight, so the climb
/// hugs the tower.
const TIGHT: (i64, i64) = (8, 3);
/// The share of a turn over which a way grows from, or shrinks to, the tower's axis.
const REACH: i64 = TURN * 3 / 8;
/// The turn of the way down.
pub const DOWN: i64 = TURN;
/// The turn of the way home.
pub const UP: i64 = TURN;
/// The angle at which the way down begins: towards the viewer and to the left, so the first
/// pass is in front of the lamp.
const DOWN_FROM: i64 = TURN * 5 / 8;
/// The angle on the circle where the way home begins: on the near half, right of the label, so
/// the turn crosses the far half first and comes back in front of the island already tight
/// round the tower, above the keeper's label (decision 0070).
pub const GATE: i64 = TURN * 7 / 8;

/// One leg of the track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leg {
    /// From the roof down round the tower and out to the circle.
    Down,
    /// Round the island.
    Circle,
    /// From the circle in to the tower and up round it to the roof.
    Up,
}

/// The fixed points of the track in one view, in picture pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Site {
    /// The tower's middle column.
    pub axis: i64,
    /// The row of a perched owl's feet: the pixel over the roof's peak.
    pub perch: i64,
    /// The row the circle is centred on.
    circle: i64,
}

/// `a` towards `b` by `t`/256.
fn lerp(a: i64, b: i64, t: i64) -> i64 {
    a + (b - a) * t / 256
}

/// `n` of `of` as 0 to 256, eased at both ends.
fn smooth(n: i64, of: i64) -> i64 {
    let p = (256 * n / of.max(1)).clamp(0, 256);
    p * p * (3 * 256 - 2 * p) / (256 * 256)
}

/// The sine and cosine of `angle`, in 1/256.
fn sin_cos(angle: i64) -> (i64, i64) {
    let a = Fx::try_from(angle.rem_euclid(TURN) >> 8).unwrap_or(0);
    (i64::from(sin(a)), i64::from(cos(a)))
}

impl Site {
    /// The track of `view`.
    pub fn of(view: &View) -> Site {
        let tower = Tower::of(view);
        let (axis, peak) = tower.peak();
        let isle = view.to_screen(BODY.cx, BODY.cy).1;
        Site {
            axis: i64::from(axis),
            perch: i64::from(peak) - 1,
            circle: i64::from(isle) - CIRCLE_RISE,
        }
    }

    /// The row the way down begins and the way home ends on, over the roof.
    pub fn top(&self) -> i64 {
        self.perch - LIFT
    }

    /// The angle of an owl `s` along `leg`.
    pub fn angle(leg: Leg, s: i64) -> i64 {
        match leg {
            Leg::Down => DOWN_FROM + s,
            Leg::Circle => s,
            Leg::Up => GATE + s,
        }
    }

    /// The middle row and half sizes, in pixels, of the turn an owl `s` along `leg` is on;
    /// all three in 1/256.
    fn ring(&self, leg: Leg, s: i64) -> (i64, (i64, i64)) {
        // From the half sizes `r`, grown to `g`/256 of them, `w`/256 of the way to the circle's.
        let between = |r: (i64, i64), g: i64, w: i64| {
            (
                lerp(r.0 * g, CIRCLE.0 * 256, w),
                lerp(r.1 * g, CIRCLE.1 * 256, w),
            )
        };
        let (top, circle) = (self.top() * 256, self.circle * 256);
        match leg {
            Leg::Circle => (circle, between(CIRCLE, 256, 0)),
            Leg::Down => (
                lerp(top, circle, smooth(s, DOWN)),
                between(
                    WIDE,
                    (256 * s / REACH).clamp(0, 256),
                    smooth(s - REACH, DOWN - REACH),
                ),
            ),
            Leg::Up => {
                // Closing in is over before the last `REACH`, which ends on the axis.
                let closed = smooth(s, UP - REACH);
                let left = (256 * (UP - s) / REACH).clamp(0, 256);
                let (rx, ry) = between(TIGHT, 256, 256 - closed);
                (
                    lerp(circle, top, smooth(s, UP)),
                    (rx * left / 256, ry * left / 256),
                )
            }
        }
    }

    /// The picture point of an owl `s` along `leg`, in 1/256 pixels.
    pub fn at(&self, leg: Leg, s: i64) -> (i64, i64) {
        let (row, (rx, ry)) = self.ring(leg, s);
        let (sin, cos) = sin_cos(Site::angle(leg, s));
        (self.axis * 256 + rx * cos / 256, row - ry * sin / 256)
    }

    /// Whether an owl `s` along `leg` is on the far half of its turn, behind the tower.
    pub fn far(leg: Leg, s: i64) -> bool {
        sin_cos(Site::angle(leg, s)).0 > 0
    }

    /// How far along `leg` an owl at `s` is after one tick at `speed` (1/256 pixels a
    /// tick): the step that moves it that far on screen, so it keeps one pace
    /// through wide turns and tight ones.
    pub fn advance(&self, leg: Leg, s: i64, speed: i64) -> i64 {
        let from = self.at(leg, s);
        let want = speed;
        let (mut lo, mut hi) = (0, TURN / 8);
        // Fourteen halvings of an eighth of a turn end 3 units apart, under 0.001 px.
        for _ in 0..14 {
            let mid = i64::midpoint(lo, hi);
            let to = self.at(leg, s + mid);
            let (dx, dy) = (
                (to.0 - from.0).unsigned_abs(),
                (to.1 - from.1).unsigned_abs(),
            );
            if i64::try_from((dx * dx + dy * dy).isqrt()).unwrap_or(i64::MAX) < want {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        s + hi
    }

    /// The circle measured along its curve.
    pub fn lap(&self) -> Lap {
        let mut before = [0; LAP_STEPS + 1];
        let mut from = self.at(Leg::Circle, 0);
        for (i, turn) in (1..=LAP_STEPS).zip(1..) {
            let to = self.at(Leg::Circle, turn * TURN / LAP_PIECES);
            let (dx, dy) = (
                (to.0 - from.0).unsigned_abs(),
                (to.1 - from.1).unsigned_abs(),
            );
            before[i] = before[i - 1] + i64::try_from((dx * dx + dy * dy).isqrt()).unwrap_or(0);
            from = to;
        }
        Lap { before }
    }
}

/// The straight pieces a lap is measured in.
const LAP_STEPS: usize = 64;
/// [`LAP_STEPS`], for sums on the angle.
const LAP_PIECES: i64 = 64;

/// The length of the circle up to each of its pieces, in 1/256 pixels.
#[derive(Clone, Copy, Debug)]
pub struct Lap {
    before: [i64; LAP_STEPS + 1],
}

impl Lap {
    /// The share of a lap, in 1/65536, that lies between the circle's right end and `angle`.
    pub fn share(&self, angle: i64) -> i64 {
        let steps = LAP_PIECES;
        let a = angle.rem_euclid(TURN);
        let whole = usize::try_from(a * steps / TURN).unwrap_or(0);
        let part = a * steps % TURN;
        let step = self.before[whole + 1] - self.before[whole];
        (self.before[whole] + step * part / TURN) * 65536 / self.length().max(1)
    }

    /// The length of a lap, in 1/256 pixels.
    pub fn length(&self) -> i64 {
        self.before[LAP_STEPS]
    }
}
