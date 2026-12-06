//! The signal flag a ship flies from a staff on its foremast: a swallow-tailed cloth with a
//! fold that runs from the hoist to the fly, lit where it turns to the light, shaded where it
//! turns away and along its underside, like the sails.
//!
//! Must not know: sessions, the hull, the sails, or whether it is drawn on a sprite or on the
//! canvas.

use ccworld_term::Rgb;

use super::WOOD;
use crate::world::canvas::{mix, shade};
use crate::world::fixed::{Fx, TAU, cos, fx, mul, round, sin};

/// Poses of the fold before the cloth is back where it began.
pub const POSES: i32 = 4;

/// What a fold that catches the light is mixed towards: warm white, as snow under a lantern.
const LIGHT: Rgb = Rgb::new(255, 250, 235);
/// How far a fold must turn to or from the light before its colour changes: 0.4.
const TURNED: Fx = 102;

/// The cloth's width and height for a hull `l` pixels long: about two sevenths of the hull by
/// a seventh, so the flag is the first thing seen on the ship; at least 3 by 2.
pub fn size(l: i32) -> (i32, i32) {
    (((2 * l + 3) / 7).max(3), ((l + 14) / 9).max(2))
}

/// Draws the staff that carries the cloth, in the masts' wood: from the row above the mast's
/// top row `mast_top` up to the row above the cloth's top row `top`, in column `x`.
pub fn staff(put: &mut dyn FnMut(i32, i32, Rgb), x: i32, top: i32, mast_top: i32) {
    for y in top - 1..mast_top {
        put(x, y, WOOD);
    }
}

/// Draws the cloth for a hull `l` long in `colour`, in pose `pose` of its fold (any integer;
/// poses repeat every `POSES`). The hoist edge is the column beside `at.0`, on the side `dir`
/// points to (1 right, -1 left), and the top row is `at.1` where the fold leaves it alone:
/// the fold lifts or drops the fly end by one pixel. `put` is given every pixel.
pub fn cloth(
    put: &mut dyn FnMut(i32, i32, Rgb),
    at: (i32, i32),
    dir: i32,
    l: i32,
    colour: Rgb,
    pose: i32,
) {
    let (wide, high) = size(l);
    let tail = if high >= 3 { (wide / 4).max(1) } else { 0 };
    for j in 0..wide {
        // One wave along the cloth, a quarter turn on with each pose; the staff holds the
        // hoist still, so the swing grows to a whole pixel at the fly.
        let turn = TAU * (4 * j - wide * pose) / (4 * wide);
        let drop = round(mul(fx(j) / (wide - 1), sin(turn)));
        let facing = cos(turn);
        let body = if facing > TURNED {
            mix(colour, LIGHT, 64)
        } else if facing < -TURNED {
            shade(colour, 196)
        } else {
            colour
        };
        let notch = (high - 2) * (j - (wide - tail) + 1).max(0) / tail.max(1);
        for r in 0..high {
            if (2 * r - (high - 1)).abs() < notch {
                continue;
            }
            let under = r == high - 1 && high >= 3;
            let c = if under { shade(body, 170) } else { body };
            put(at.0 + dir * (1 + j), at.1 + r + drop, c);
        }
    }
}
