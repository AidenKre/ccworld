//! The spotlight: a tight shaft from the lamp to a pool of light on one ship.
//!
//! Must not know: sessions, files, cells.

use ccworld_term::Rgb;

use super::canvas::Canvas;
use super::fixed::{Fx, ONE, div, fx, hypot, mul};
use super::geo::View;

/// The beam's colour.
const LIGHT: Rgb = Rgb::new(255, 238, 176);

/// Paints the pool of light around `target` and the shaft from `lamp` to it.
pub fn paint_spotlight(c: &mut Canvas, view: &View, lamp: (i32, i32), target: (i32, i32)) {
    let r = (view.len(fx(27), 9), view.len(fx(11), 4));
    pool(c, target, r);
    shaft(c, view, lamp, target, r);
}

/// An ellipse of light with a brighter rim and a hard edge.
fn pool(c: &mut Canvas, (tx, ty): (i32, i32), (rx, ry): (i32, i32)) {
    let den = i64::from(rx * ry).pow(2);
    for y in ty - ry..=ty + ry {
        for x in tx - rx..=tx + rx {
            let num = i64::from((x - tx) * ry).pow(2) + i64::from((y - ty) * rx).pow(2);
            if num >= den {
                continue;
            }
            // Thousandths of the squared radius, so the 0.74 and 0.93 steps stay exact.
            let d = num * 1000 / den;
            let a = match d {
                0..740 => 51,
                740..930 => 77,
                _ => 77 * (1000 - d) / 70,
            };
            c.add(x, y, LIGHT, u16::try_from(a).unwrap_or(0));
        }
    }
}

/// The shaft: widest at the pool, fading towards the lamp end and at its edges.
fn shaft(c: &mut Canvas, view: &View, lamp: (i32, i32), target: (i32, i32), r: (i32, i32)) {
    let (ux, uy) = (target.0 - lamp.0, target.1 - lamp.1);
    let dist2 = i64::from(ux).pow(2) + i64::from(uy).pow(2);
    if dist2 == 0 {
        return;
    }
    let dist = hypot(fx(ux), fx(uy));
    // Half the pool's width seen across the shaft.
    let end = hypot(div(fx(r.0 * uy), dist), div(fx(r.1 * ux), dist));
    let thin = 307 * view.k;
    for y in lamp.1.min(target.1 - r.1)..=lamp.1.max(target.1 + r.1) {
        for x in lamp.0.min(target.0 - r.0)..=lamp.0.max(target.0 + r.0) {
            let (dx, dy) = (x - lamp.0, y - lamp.1);
            let dot = i64::from(dx) * i64::from(ux) + i64::from(dy) * i64::from(uy);
            if dot < 0 || dot > dist2 {
                continue;
            }
            let along: Fx = Fx::try_from(dot * i64::from(ONE) / dist2).unwrap_or(ONE);
            let off = div(fx((dx * uy - dy * ux).abs()), dist);
            let wide = thin + mul(end - thin, along);
            if off >= wide {
                continue;
            }
            let q = div(off, wide);
            let core = ONE - mul(q, q);
            let amp = 82 - mul(36, along);
            let ramp = div(ONE - along, 31).min(ONE);
            let a = mul(mul(core, amp), ramp);
            c.add(x, y, LIGHT, u16::try_from(a).unwrap_or(0));
        }
    }
}
