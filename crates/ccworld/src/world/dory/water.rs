//! The water a dory may use: which pixels of the picture the land and its snow, the things
//! standing on it, the skerries' rocks and the harbour works cover, read once with the scene
//! from the very painting it shows, and whether a dory placed at a point, with room round it,
//! touches any of them. Drifting ice lies flat on the water and is not in the way. Only the
//! rows a dory on the sea can reach are kept, one bit a pixel.
//!
//! Must not know: ships, a dory's trip, time, how long a scene is kept.

use std::ops::Range;

use ccworld_term::Rgb;

use super::super::canvas::Canvas;
use super::super::geo::{LandMask, View};
use super::super::scene::paint_solid_statics;
use super::sprite::glow_reach;
use super::{dory_box, dory_size};

/// Pixels in one word of a row.
const BITS: i32 = 64;

/// The covered pixels of the rows of one picture a dory can reach, a bit each. Everything off
/// those rows or off the picture's sides counts as covered, so no dory is placed or rowed
/// where it would be cut off. The default holds no rows: everything is covered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Water {
    /// Picture width.
    w: i32,
    /// The picture rows kept.
    rows: Range<i32>,
    /// Words per kept row.
    words: usize,
    /// Row by row from `rows.start`, bit `x % 64` of word `x / 64` set where `x` is covered.
    bits: Vec<u64>,
}

impl Water {
    /// The water of `view`, painted on its own canvases: for drawing without a scene.
    pub fn for_view(view: &View) -> Water {
        let mut a = Canvas::new(view.w, view.h);
        let mut b = Canvas::new(view.w, view.h);
        Water::painted(view, &LandMask::new(view), &mut a, &mut b)
    }

    /// The water of `view`, read from the solid statics painted with `mask` over two grounds
    /// of different colour on `a` and `b`, each the picture's size: every pixel they paint
    /// differently on the two, as a layer that blends over the sea changes at least one of
    /// them. Leaves `a` and `b` painted over.
    pub fn painted(view: &View, mask: &LandMask, a: &mut Canvas, b: &mut Canvas) -> Water {
        let ground = |c: &mut Canvas, col: Rgb| {
            c.rect((0, 0), (view.w - 1, view.h - 1), col, 256);
            let blank = c.get(0, 0).unwrap_or(col);
            paint_solid_statics(c, view, mask);
            blank
        };
        let (ga, gb) = (
            ground(a, Rgb::new(0, 0, 0)),
            ground(b, Rgb::new(77, 133, 201)),
        );
        let (pa, pb) = (a.pixels(), b.pixels());
        let width = usize::try_from(view.w).unwrap_or(0);
        Water::from_rows(view.w, reach_rows(view), |x, y| {
            let i = usize::try_from(y).unwrap_or(0) * width + usize::try_from(x).unwrap_or(0);
            pa.get(i).is_some_and(|p| *p != ga) || pb.get(i).is_some_and(|p| *p != gb)
        })
    }

    /// The water of a `w` pixel wide picture over `rows`, `cover` saying whether each pixel
    /// in them is covered.
    pub(super) fn from_rows(w: i32, rows: Range<i32>, cover: impl Fn(i32, i32) -> bool) -> Water {
        let words = usize::try_from((w.max(0) + BITS - 1) / BITS).unwrap_or(0);
        let mut bits = Vec::with_capacity(words * rows.len());
        for y in rows.clone() {
            let row = bits.len();
            bits.resize(row + words, 0);
            for x in (0..w).filter(|&x| cover(x, y)) {
                bits[row + usize::try_from(x / BITS).unwrap_or(0)] |= 1 << (x % BITS);
            }
        }
        Water {
            w: w.max(0),
            rows,
            words,
            bits,
        }
    }

    /// Whether any pixel of the inclusive box (left, top, right, bottom) is covered, or lies
    /// off the kept rows or the picture's sides. An empty box is not covered.
    pub(super) fn covered(&self, (x0, y0, x1, y1): (i32, i32, i32, i32)) -> bool {
        if x0 > x1 || y0 > y1 {
            return false;
        }
        if x0 < 0 || x1 >= self.w || !self.rows.contains(&y0) || !self.rows.contains(&y1) {
            return true;
        }
        let word = |x: i32| usize::try_from(x / BITS).unwrap_or(0);
        // Bits x0 % 64 and up of the first word, and up to x1 % 64 of the last.
        let low = u64::MAX << (x0 % BITS);
        let high = u64::MAX >> (BITS - 1 - x1 % BITS);
        (y0..=y1).any(|y| {
            let row = usize::try_from(y - self.rows.start).unwrap_or(0) * self.words;
            (word(x0)..=word(x1)).any(|i| {
                let mut m = u64::MAX;
                if i == word(x0) {
                    m &= low;
                }
                if i == word(x1) {
                    m &= high;
                }
                self.bits.get(row + i).is_some_and(|b| b & m != 0)
            })
        })
    }

    /// For the rows `y0..=y1`, how many of the columns left of each `x` (0 to the width) are
    /// covered in any of them, so a box over these rows from `xa` to `xb` is covered where the
    /// counts at `xb + 1` and `xa` differ. `None` when either row is off the kept rows, where
    /// every box counts as covered.
    fn covered_columns(&self, y0: i32, y1: i32) -> Option<Vec<u32>> {
        if !self.rows.contains(&y0) || !self.rows.contains(&y1) {
            return None;
        }
        let mut any = vec![0u64; self.words];
        for y in y0..=y1 {
            let row = usize::try_from(y - self.rows.start).unwrap_or(0) * self.words;
            for (a, b) in any.iter_mut().zip(self.bits.iter().skip(row)) {
                *a |= b;
            }
        }
        let mut counts = Vec::with_capacity(usize::try_from(self.w).unwrap_or(0) + 1);
        let mut n = 0;
        counts.push(n);
        for x in 0..self.w {
            let word = any.get(usize::try_from(x / BITS).unwrap_or(0)).copied();
            n += u32::from(word.is_some_and(|b| b >> (x % BITS) & 1 == 1));
            counts.push(n);
        }
        Some(counts)
    }

    /// The bytes the map holds.
    pub fn bytes(&self) -> usize {
        self.bits.len() * std::mem::size_of::<u64>()
    }
}

/// The rows a dory's box can reach with its plank on a sea row and the room `clear` asks for:
/// `clear` turns down a plank whose room above or below leaves the sea rows, so no box it
/// asks about reaches past these.
fn reach_rows(view: &View) -> Range<i32> {
    let (_, top, _, bottom) = dory_box(view, (0, 0));
    let first = view.hz + 2;
    let last = view.bottom - 3;
    (first + top).min(first)..(last + bottom + 1).max(last + 1)
}

/// Whether a dory at `at` (as `paint_dory` places it) with `room` pixels round its box across
/// and down is on open water of `water`: its plank on a sea row however far it moves within
/// the room, nothing of the picture under it, and its lantern's glow, which reaches past the
/// bow, inside the picture's sides as well.
pub(super) fn clear(view: &View, water: &Water, at: (i32, i32), room: (i32, i32)) -> bool {
    let (x0, y0, x1, y1) = dory_box(view, at);
    // The bow, and so the glow, may point either way.
    let glow = glow_reach(dory_size(view));
    x0 - room.0 - glow >= 0
        && x1 + room.0 + glow < view.w
        && view.on_sea_row(at.1 - room.1)
        && view.on_sea_row(at.1 + room.1)
        && !water.covered((x0 - room.0, y0 - room.1, x1 + room.0, y1 + room.1))
}

/// [`clear`] for the points `xs` of row `y`, in order, with the rows of every box read once for
/// the whole row: the planner asks this of each point of a window round a ship, and asking
/// [`clear`] point by point was most of a plan's cost.
pub(super) fn clear_row(
    view: &View,
    water: &Water,
    y: i32,
    xs: Range<i32>,
    room: (i32, i32),
) -> Vec<bool> {
    let (bx0, y0, bx1, y1) = dory_box(view, (0, y));
    let glow = glow_reach(dory_size(view));
    let (ya, yb) = (y0 - room.1, y1 + room.1);
    let on_sea = view.on_sea_row(y - room.1) && view.on_sea_row(y + room.1);
    // A negative room can make the box empty, which `covered` answers on its own terms.
    let counts = (on_sea && room.0 >= 0 && ya <= yb)
        .then(|| water.covered_columns(ya, yb))
        .flatten();
    let Some(counts) = counts else {
        return xs.map(|x| clear(view, water, (x, y), room)).collect();
    };
    // A box reaching off the map's sides has no count at one end, and counts as covered.
    let count = |x: i32| usize::try_from(x).ok().and_then(|i| counts.get(i).copied());
    xs.map(|x| {
        let (xa, xb) = (x + bx0 - room.0, x + bx1 + room.0);
        xa - glow >= 0
            && xb + glow < view.w
            && count(xb + 1).zip(count(xa)).is_some_and(|(b, a)| a == b)
    })
    .collect()
}
