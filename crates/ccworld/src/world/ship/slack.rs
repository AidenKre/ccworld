//! Slack canvas: a sail with no wind in it hangs from what it is tied to in dull folds. On a
//! yard it is longest where it is made fast and narrows downwards, where a full sail widens; a
//! sail of the sloop keeps every fastened edge of the full one, and its loose edges droop.
//!
//! Must not know: why a sail is slack, or how the spars, the stay and the hull are drawn.

use ccworld_term::Rgb;

use super::{CANVAS, pct};
use crate::world::canvas::shade;
use crate::world::fixed::{Fx, mul};
use crate::world::sprite::Sprite;

/// The side of a fold that faces the light: duller than the shaded side of a full sail.
const FOLD: Fx = 186;
/// The hollow between two folds.
const HOLLOW: Fx = 128;
/// What the lowest row of the cloth keeps of its light, as a full sail's foot does.
const FOOT: Fx = 205;
/// How far the foot of a sloop's foresail rises between its two corners: at the middle, a
/// quarter of this in percent of the sail's width.
const LIFT: i32 = 38;

/// One end of a hanging sail: its column, the row under the spar and the row of its foot.
pub(super) type End = (i32, i32, i32);

/// The cloth between `fast`, the end where it is made fast, and `free`, both columns included:
/// each column hangs straight down from the line between the two tops to the line between the
/// two feet. Every other column is a hollow, the fast one a fold.
pub(super) fn hang(sp: &mut Sprite, fast: End, free: End) {
    let span = (free.0 - fast.0).abs();
    let step = (free.0 - fast.0).signum();
    let between = |a: i32, b: i32, k: i32| a + (b - a) * k / span.max(1);
    for k in 0..=span {
        let light = if k % 2 == 0 { FOLD } else { HOLLOW };
        let foot = between(fast.2, free.2, k);
        for y in between(fast.1, free.1, k)..=foot {
            let tone = if y == foot { mul(light, FOOT) } else { light };
            sp.put(fast.0 + step * k, y, shade(CANVAS, tone));
        }
    }
}

/// The colour of column `k` of a sloop's sail, counted from the mast; `foot` is its lowest row.
/// Every third column is a hollow: heavy cloth falls in uneven folds.
fn fold(k: i32, foot: bool) -> Rgb {
    let light = if hollow(k) { HOLLOW } else { FOLD };
    shade(CANVAS, if foot { mul(light, FOOT) } else { light })
}

/// Whether column `k` of a sloop's sail lies between two folds.
fn hollow(k: i32) -> bool {
    k % 3 == 2
}

/// The foresail of a sloop: tied to its stay from `head`, by the mast, to `tack`, on the
/// bowsprit. Each column falls straight down from the stay. The free corner hangs a little
/// before the mast down to the row `low`; the foot rises from there and comes back to the tack.
pub(super) fn foresail(sp: &mut Sprite, head: (i32, i32), tack: (i32, i32), low: i32) {
    let (n, drop) = ((tack.0 - head.0).max(1), tack.1 - head.1);
    let corner = pct(n, 18).max(1);
    let by_the_mast = head.1 + (low - head.1) * 45 / 100;
    for k in 0..=n {
        // The pixels `Sprite::line` gives the stay's edge of the full sail.
        let top = head.1 + (2 * drop * k + n) / (2 * n);
        let foot = if k <= corner {
            by_the_mast + (low - by_the_mast) * k / corner
        } else {
            let (j, m) = (k - corner, n - corner);
            let rise = LIFT * n * j * (m - j) / (m * m);
            let straight = 100 * (tack.1 - low) * j / m;
            // A narrow sail is so low by the tack that a ragged hem would leave holes in it.
            let hem = i32::from(n > 8 && hollow(k));
            low + (straight - rise + 50).div_euclid(100) - hem
        };
        let foot = foot.max(top);
        for y in top..=foot {
            sp.put(head.0 + k, y, fold(k, y == foot));
        }
    }
}

/// The mainsail of a sloop, aft of the mast in column `mx`: laced to the mast and to the gaff
/// that falls from the row `y1` by the mast to two rows lower `w` columns aft, its outer corner
/// at the boom's end, one column further. The boom lies under the row `foot`: the loose edge
/// falls in between gaff and boom, and the belly sags over the middle of the boom.
pub(super) fn mainsail(sp: &mut Sprite, (mx, y1, foot): (i32, i32, i32), w: i32) {
    let end = y1 + 2;
    let high = foot - end - 1;
    // The last column of the row `y`: under the gaff's end at the top, at the boom's end at the
    // foot, and drawn in towards the mast between them.
    let edge = |y: i32| {
        let t = (y - end - 1).max(0);
        let falls_in = pct(w, 20) * 8 * t * (high - t);
        let square = (high * high).max(1);
        w - 1 + i32::from(2 * t >= high) - (falls_in + square) / (2 * square)
    };
    // The columns at either end of the boom that the belly leaves bare.
    let bight = (w + 2) / 4;
    for k in 0..=w {
        // The pixels `Sprite::line` gives the gaff; the cloth starts in the row under them.
        let gaff = end.min(y1 + (4 * k + w - 1) / (2 * (w - 1)));
        let low = foot + i32::from((bight..=w - bight).contains(&k));
        for y in (gaff + 1..=low).filter(|&y| k <= edge(y)) {
            sp.put(mx - 1 - k, y, fold(k, y == low));
        }
    }
}
