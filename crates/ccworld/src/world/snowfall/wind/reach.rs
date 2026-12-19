//! Which eddy slots can reach each part of the picture around one instant, so that a flake
//! asks only those: at any one place most gusts are too far off to hold it at all.
//!
//! Must not know: flakes, sessions, files, cells, painting.

use super::{ONE, SLOTS, Slot, Wind};

#[cfg(test)]
mod tests;

/// Parts of the picture across.
const ACROSS: usize = 8;
/// Parts of the picture down.
const DOWN: usize = 4;
/// Milliseconds either side of the planned instant that a plan covers. A walk asks about
/// instants at most two steps of a flake's fall and 200 ms away, each step under a second.
const SPAN_MS: i64 = 3000;
/// The furthest instant from 0 that is planned for: beyond it the arithmetic could overflow.
const FAR_MS: i64 = 1 << 50;
/// Every slot.
const ALL: u32 = (1 << SLOTS) - 1;

const _: () = assert!(SLOTS < 32);

/// For each part of the picture, the slots that can hold anything there at any instant of a
/// span, one bit each.
#[derive(Clone, Copy, Debug)]
pub(super) struct Reach {
    /// The first instant covered; past `to` when none is.
    from: i64,
    /// The last instant covered.
    to: i64,
    /// Pixels across and down one part, in fixed point; above 0 when any instant is covered.
    part: (i64, i64),
    /// The masks, row by row.
    masks: [[u32; ACROSS]; DOWN],
}

impl Reach {
    /// A plan that covers nothing, so that every slot is asked.
    pub(super) const NONE: Reach = Reach {
        from: 1,
        to: 0,
        part: (0, 0),
        masks: [[0; ACROSS]; DOWN],
    };

    /// The slots that may hold anything at `(x, y)` at `t_ms`, one bit each: every slot for
    /// an instant or a place the plan does not cover.
    pub(super) fn slots(&self, x: i64, y: i64, t_ms: i64) -> u32 {
        if !(self.from..=self.to).contains(&t_ms) {
            return ALL;
        }
        let column = usize::try_from(x.div_euclid(self.part.0)).unwrap_or(ACROSS);
        let row = usize::try_from(y.div_euclid(self.part.1)).unwrap_or(DOWN);
        let found = self.masks.get(row).and_then(|masks| masks.get(column));
        found.copied().unwrap_or(ALL)
    }
}

/// Which of `count` parts, each `size` long from 0 on, hold any of `first..=last`, one bit
/// each.
fn touched(first: i64, last: i64, size: i64, count: usize) -> u32 {
    let mut bits = 0;
    let mut start = 0;
    for k in 0..count {
        if first < start + size && last >= start {
            bits |= 1 << k;
        }
        start += size;
    }
    bits
}

impl Wind {
    /// Plans for the instants around `now_ms`, so that [`Wind::held`] asks only the slots
    /// that can reach the place. It changes no answer.
    pub(in crate::world::snowfall) fn plan(&mut self, now_ms: i64) {
        self.reach = Reach::NONE;
        let part = (self.w * ONE / 8, self.rows * ONE / 4);
        if part.0 <= 0 || part.1 <= 0 || !(-FAR_MS..=FAR_MS).contains(&now_ms) {
            return;
        }
        let (from, to) = (now_ms - SPAN_MS, now_ms + SPAN_MS);
        let mut masks = [[0_u32; ACROSS]; DOWN];
        for i in 0..SLOTS {
            let Slot {
                life_ms,
                turn_ms,
                phase_ms,
                ..
            } = self.slots[i];
            let first = (from + phase_ms).div_euclid(turn_ms).max(0);
            let last = (to + phase_ms).div_euclid(turn_ms);
            for turn in first..=last {
                let began = turn * turn_ms - phase_ms;
                let (young, old) = ((from - began).max(0), (to - began).min(life_ms - 1));
                if young > old {
                    continue;
                }
                let gust = self.kept(i, turn);
                // The centre only ever moves one way, so it is between these two all along.
                let (early, late) = (gust.across(young, life_ms), gust.across(old, life_ms));
                // A gust holds nothing at three radii, so one short of that is its last place.
                let (rx, ry) = (3 * gust.radius.0 - 1, 3 * gust.radius.1 - 1);
                let columns = touched(early.min(late) - rx, early.max(late) + rx, part.0, ACROSS);
                let rows = touched(gust.centre.1 - ry, gust.centre.1 + ry, part.1, DOWN);
                for (y, row) in masks.iter_mut().enumerate() {
                    if rows & (1 << y) != 0 {
                        for (x, mask) in row.iter_mut().enumerate() {
                            *mask |= ((columns >> x) & 1) << i;
                        }
                    }
                }
            }
        }
        self.reach = Reach {
            from,
            to,
            part,
            masks,
        };
    }

    /// Whether the last plan covers `t_ms`.
    #[cfg(test)]
    pub(in crate::world::snowfall) fn planned_for(&self, t_ms: i64) -> bool {
        (self.reach.from..=self.reach.to).contains(&t_ms)
    }
}
