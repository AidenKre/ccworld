//! Slack canvas: a sail with no wind in it hangs from its spar in folds, longest where it is
//! made fast and shortest at its free end, so it narrows downwards where a full sail widens.
//!
//! Must not know: why a sail is slack, or which spar it hangs from.

use super::CANVAS;
use crate::world::canvas::shade;
use crate::world::fixed::{Fx, mul};
use crate::world::sprite::Sprite;

/// The side of a fold that faces the light: duller than the shaded side of a full sail.
const FOLD: Fx = 186;
/// The hollow between two folds.
const HOLLOW: Fx = 128;
/// What the lowest row of the cloth keeps of its light, as a full sail's foot does.
const FOOT: Fx = 205;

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
