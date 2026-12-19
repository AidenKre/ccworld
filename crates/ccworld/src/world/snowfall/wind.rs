//! The wind of the drifting snow: gusts, each a soft-edged region that swells, travels the way
//! it pushes and dies away, and one big gust every so often. The field is how far a near flake
//! is held off its own column, not a speed, so the snow never clumps. All of it is a function
//! of place and time in integers (ADR 0003).
//!
//! Must not know: flakes, sessions, files, cells, painting.

use crate::world::rng::Rng;
use reach::Reach;

mod reach;

#[cfg(test)]
mod tests;

/// 1.0 in the 16-bit fixed point of this module and its parent.
pub(super) const ONE: i64 = 1 << 16;

/// `n` thousandths in fixed point.
pub(super) const fn milli(n: i64) -> i64 {
    n * ONE / 1000
}

/// The `k`th draw of thing `i`: a repeatable fraction of 1.
pub(super) fn draw(i: u64, k: u64) -> i64 {
    let seed = i.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ k.wrapping_mul(0xD1B5_4A32_D192_ED03);
    i64::try_from(Rng::new(seed).next_u64() >> 48).unwrap_or(0)
}

/// `a * b` in fixed point, rounded down.
pub(super) const fn times(a: i64, b: i64) -> i64 {
    (a * b) >> 16
}

/// Entries of the `exp(-u)` table in one unit of `u`.
const EXP_STEPS: i64 = 16;
/// Past this `u` (three radii) a gust is under a thousandth of a pixel.
const EXP_END: i64 = 9;
/// Length of the `exp(-u)` table.
const EXP_LEN: usize = 145;

/// `exp(-k/16)` for every entry, built from `exp(-1/16)` in 32 bits.
const EXP: [i64; EXP_LEN] = {
    let mut table = [0; EXP_LEN];
    let mut v: u64 = 1 << 32;
    let mut k = 0;
    while k < EXP_LEN {
        table[k] = ((v + (1 << 15)) >> 16).cast_signed();
        v = (v * 4_034_748_382) >> 32;
        k += 1;
    }
    table
};

/// `exp(-u)` for `u` from 0, both in fixed point; 0 from `u` = 9 on.
pub(super) fn bell(u: i64) -> i64 {
    if u >= EXP_END * ONE {
        return 0;
    }
    let at = u.max(0) * EXP_STEPS;
    let i = usize::try_from(at >> 16).unwrap_or(0);
    let (a, b) = (EXP[i], EXP[i + 1]);
    a + times(b - a, at & (ONE - 1))
}

/// `sin(pi * p)` squared for `p` = 0, 1/128 .. 1/2.
const SWELL: [i64; 65] = [
    0, 39, 158, 355, 630, 982, 1411, 1915, 2494, 3146, 3869, 4662, 5522, 6448, 7438, 8489, 9598,
    10762, 11980, 13248, 14563, 15922, 17321, 18758, 20228, 21729, 23256, 24806, 26375, 27960,
    29556, 31160, 32768, 34376, 35980, 37576, 39161, 40730, 42280, 43807, 45308, 46778, 48215,
    49614, 50973, 52288, 53556, 54774, 55938, 57047, 58098, 59088, 60014, 60874, 61667, 62390,
    63042, 63621, 64125, 64554, 64906, 65181, 65378, 65497, 65536,
];

/// A gust's strength at share `p` of its life: 0 at its first stir and when gone, 1 halfway.
pub(super) fn swell(p: i64) -> i64 {
    let p = p.clamp(0, ONE);
    let at = p.min(ONE - p) * 128;
    let i = usize::try_from(at >> 16).unwrap_or(0);
    let a = SWELL[i];
    let b = SWELL[(i + 1).min(SWELL.len() - 1)];
    a + times(b - a, at & (ONE - 1))
}

/// One kind of gust.
struct Kind {
    /// How many take turns at once.
    slots: u64,
    /// Smallest radius across, pixels, and how much more the largest has.
    radius: (i64, i64),
    /// The most it holds a near flake off its column, pixels in fixed point.
    push: i64,
    /// Milliseconds from first stir to gone; each slot runs 0.8 to 1.2 of it.
    life_ms: i64,
    /// Pixels a second it travels, the way it pushes.
    travel: i64,
}

/// Broad, middling, eddies. Push over radius stays near 0.05, so an edge never bunches flakes.
const KINDS: [Kind; 3] = [
    Kind {
        slots: 1,
        radius: (140, 80),
        push: milli(4500),
        life_ms: 18_000,
        travel: 14,
    },
    Kind {
        slots: 6,
        radius: (55, 35),
        push: milli(2600),
        life_ms: 12_000,
        travel: 10,
    },
    Kind {
        slots: 12,
        radius: (24, 14),
        push: milli(1300),
        life_ms: 8_000,
        travel: 7,
    },
];

/// Gust slots of all kinds.
const SLOTS: usize = 19;
/// Every gust's push, times this.
const STRENGTH: i64 = milli(1300);
/// Every gust's radius, times this.
const SIZE: i64 = milli(900);
/// Every gust's travel, times this.
const SPEED: i64 = milli(900);
/// Share of a slot's turn spent in a gust, percent; it rests for the other 15.
const BUSY_PCT: i64 = 85;
/// A region's height over its width.
const SQUASH: i64 = milli(700);

/// A beginning no instant is within a turn of.
const NEVER_BEGAN: i64 = i64::MIN / 4;

/// One gust: a turn of a slot.
#[derive(Clone, Copy, Debug, Default)]
struct Gust {
    /// The slot's turn this is, plus 1; 0 for no gust.
    turn: i64,
    /// Radius across and down, pixels in fixed point.
    radius: (i64, i64),
    /// Where its centre is at the height of its swell.
    centre: (i64, i64),
    /// Pixels a second across, signed.
    velocity: i64,
    /// Its push at its height, signed: right positive.
    push: i64,
}

impl Gust {
    /// Where its centre is across at `age` of a life of `life_ms`.
    fn across(&self, age: i64, life_ms: i64) -> i64 {
        self.centre.0 + self.velocity * (age - life_ms / 2) / 1000
    }
}

/// What never changes about a slot.
#[derive(Clone, Copy, Debug)]
struct Slot {
    /// Which kind of gust it makes.
    kind: usize,
    /// Milliseconds a gust of it lives.
    life_ms: i64,
    /// Milliseconds from one gust's first stir to the next's.
    turn_ms: i64,
    /// Added to the clock, so that slots are out of step; 64 whole turns ahead, so the
    /// instants just before time 0 count on like any other.
    phase_ms: i64,
    /// The turn last asked about, and the instant it began, on the clock of the caller: a
    /// frame's flakes ask about instants a second or two apart, nearly all in one turn.
    asked: (i64, i64),
    /// The last two gusts worked out, by the turn's parity: a frame asks about instants a few
    /// seconds apart at most.
    gusts: [Gust; 2],
}

/// The eddies and gusts over one picture.
#[derive(Debug)]
pub(super) struct Wind {
    /// Picture width in pixels.
    w: i64,
    /// Rows the flakes fall through.
    rows: i64,
    /// The slots.
    slots: [Slot; SLOTS],
    /// Which slots can hold anything where, around the instant last planned for.
    reach: Reach,
}

impl Wind {
    /// The wind over a picture `w` pixels wide with `rows` rows of falling snow.
    pub(super) fn new(w: i64, rows: i64) -> Wind {
        let empty = Slot {
            kind: 0,
            life_ms: 1,
            turn_ms: 1,
            phase_ms: 0,
            asked: (0, NEVER_BEGAN),
            gusts: [Gust::default(); 2],
        };
        let mut slots = [empty; SLOTS];
        let kinds = (0..KINDS.len()).flat_map(|k| (0..KINDS[k].slots).map(move |_| k));
        for ((slot, kind), id) in slots.iter_mut().zip(kinds).zip(1u64..) {
            let life_ms = times(
                KINDS[kind].life_ms,
                milli(800) + times(milli(400), draw(id, 20)),
            );
            let turn_ms = life_ms * 100 / BUSY_PCT;
            *slot = Slot {
                kind,
                life_ms,
                turn_ms,
                phase_ms: times(turn_ms, draw(id, 21)) + 64 * turn_ms,
                ..empty
            };
        }
        Wind {
            w,
            rows,
            slots,
            reach: Reach::NONE,
        }
    }

    /// The gust of slot `id` in its turn `turn`.
    fn gust(&self, id: u64, kind: &Kind, turn: i64) -> Gust {
        let id = id * 1_000_003 + u64::try_from(turn).unwrap_or(0);
        let across = kind.radius.0 * ONE + kind.radius.1 * draw(id, 22);
        let r = times(across, SIZE);
        let dir = if draw(id, 23) < ONE / 2 { 1 } else { -1 };
        let push = times(
            times(kind.push, STRENGTH),
            milli(600) + times(milli(400), draw(id, 26)),
        );
        Gust {
            turn: turn + 1,
            radius: (r, times(r, SQUASH)),
            centre: (
                (times(milli(1200), draw(id, 24)) - milli(100)) * self.w,
                draw(id, 25) * self.rows,
            ),
            velocity: dir * kind.travel * SPEED,
            push: dir * push,
        }
    }

    /// The gust of slot `i`'s turn `turn`, kept by the turn's parity.
    fn kept(&mut self, i: usize, turn: i64) -> &Gust {
        let parity = usize::from(turn & 1 == 1);
        if self.slots[i].gusts[parity].turn != turn + 1 {
            let (id, kind) = (i as u64 + 1, self.slots[i].kind);
            self.slots[i].gusts[parity] = self.gust(id, &KINDS[kind], turn);
        }
        &self.slots[i].gusts[parity]
    }

    /// How far the eddies hold a near flake at `(x, y)` off its column at `t_ms`: pixels in
    /// fixed point, right positive.
    pub(super) fn held(&mut self, x: i64, y: i64, t_ms: i64) -> i64 {
        let mut held = 0;
        let mut left = self.reach.slots(x, y, t_ms);
        while left != 0 {
            let i = usize::try_from(left.trailing_zeros()).unwrap_or(0);
            left &= left - 1;
            held += self.held_by(i, x, y, t_ms);
        }
        held
    }

    /// What slot `i` alone adds to [`Wind::held`].
    fn held_by(&mut self, i: usize, x: i64, y: i64, t_ms: i64) -> i64 {
        let slot = &mut self.slots[i];
        let (mut turn, began) = slot.asked;
        if !(0..slot.turn_ms).contains(&(t_ms - began)) {
            turn = (t_ms + slot.phase_ms).div_euclid(slot.turn_ms);
            slot.asked = (turn, turn * slot.turn_ms - slot.phase_ms);
        }
        let age = t_ms - slot.asked.1;
        let life_ms = slot.life_ms;
        if age >= life_ms || turn < 0 {
            return 0;
        }
        let gust = self.kept(i, turn);
        let dy = y - gust.centre.1;
        if dy.abs() >= 3 * gust.radius.1 {
            return 0;
        }
        let dx = x - gust.across(age, life_ms);
        if dx.abs() >= 3 * gust.radius.0 {
            return 0;
        }
        let (dx, dy) = (dx * ONE / gust.radius.0, dy * ONE / gust.radius.1);
        let near = bell(times(dx, dx) + times(dy, dy));
        if near > 0 {
            let share = age * ONE / life_ms;
            times(times(gust.push, swell(share)), near)
        } else {
            0
        }
    }
}

/// Milliseconds between the big gusts' turns; each starts up to `BIG_LATE_MS` late.
const BIG_EVERY_MS: i64 = 12_000;
/// The most a big gust starts late.
const BIG_LATE_MS: i64 = 3_000;
/// Milliseconds from its first stir to gone.
const BIG_LIFE_MS: i64 = 10_000;
/// Pixels a second it travels. With its push a near flake then moves under a pixel a frame.
const BIG_TRAVEL: i64 = 12;
/// Radius across, pixels.
const BIG_RADIUS: i64 = 92 * ONE;
/// Its push on a near flake, pixels.
const BIG_PUSH: i64 = 23 * ONE;

/// The big gusts that are blowing at one instant, ready to be read at many places.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct BigGusts {
    /// `(centre x, centre y, push now)`; a push of 0 holds nothing.
    blowing: [(i64, i64, i64); 2],
}

impl BigGusts {
    /// The big gusts over a `w` by `rows` picture at `t_ms`.
    pub(super) fn at(w: i64, rows: i64, t_ms: i64) -> BigGusts {
        let now = t_ms.div_euclid(BIG_EVERY_MS);
        let mut blowing = [(0, 0, 0); 2];
        for (kept, n) in blowing.iter_mut().zip([now - 1, now]) {
            let Ok(count) = u64::try_from(n) else {
                continue;
            };
            let id = count + 7_000_000;
            let start = n * BIG_EVERY_MS + 1000 + times(BIG_LATE_MS, draw(id, 30));
            let age = t_ms - start;
            if !(0..BIG_LIFE_MS).contains(&age) {
                continue;
            }
            // Turn about, so one is seen each way.
            let dir = if count % 2 == 0 { 1 } else { -1 };
            let drift = dir * BIG_TRAVEL * ONE * (age - BIG_LIFE_MS / 2) / 1000;
            let cx = w * (milli(400) + times(milli(200), draw(id, 31))) + drift;
            let cy = rows * (milli(300) + times(milli(400), draw(id, 32)));
            let push = times(BIG_PUSH, swell(age * ONE / BIG_LIFE_MS));
            *kept = (cx, cy, dir * push);
        }
        BigGusts { blowing }
    }

    /// How far they hold a near flake at `(x, y)` off its column: pixels in fixed point.
    pub(super) fn held(&self, x: i64, y: i64) -> i64 {
        let mut held = 0;
        for &(cx, cy, push) in &self.blowing {
            if push == 0 {
                continue;
            }
            let dx = (x - cx) * ONE / BIG_RADIUS;
            let dy = (y - cy) * ONE / times(BIG_RADIUS, SQUASH);
            held += times(push, bell(times(dx, dx) + times(dy, dy)));
        }
        held
    }
}
