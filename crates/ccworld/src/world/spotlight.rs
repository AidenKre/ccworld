//! The spotlight: a tight shaft from the lamp to a pool of light on one ship.
//!
//! Must not know: sessions, files, cells.

#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

use super::canvas::Canvas;
use super::fixed::{Fx, ONE, div, fx, hypot, mul};
use super::geo::View;

/// The beam's colour.
pub(super) const LIGHT: Rgb = Rgb::new(255, 238, 176);

/// Milliseconds the beam takes to glide from one ship to the next.
pub const GLIDE_MS: u64 = 1_000;

/// The beam's end `ms` milliseconds into a glide from `from` to `to`, on a smoothstep that
/// holds at `to` from `GLIDE_MS` on.
pub fn glide(from: (i32, i32), to: (i32, i32), ms: u64) -> (i32, i32) {
    let s = i64::try_from(ms.min(GLIDE_MS)).unwrap_or(0);
    // s in thousandths: s*s*(3 - 2s) over 1000^3, exact in i64.
    let eased = s * s * (3_000 - 2 * s);
    let at = |a: i32, b: i32| {
        i32::try_from(i64::from(a) + i64::from(b - a) * eased / 1_000_000_000).unwrap_or(a)
    };
    (at(from.0, to.0), at(from.1, to.1))
}

/// The beam's glide between ships: where it set out from, the ship it heads for and when.
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    /// Where the beam's end was when it set out for `key`.
    from: (i32, i32),
    /// The `ShipDraw.key` of the ship the beam is on.
    key: u64,
    /// The `t_ms` the glide began.
    start_ms: u64,
    /// Where the beam's end was drawn last frame.
    at: (i32, i32),
}

impl Glide {
    /// Moves `state` on to `t_ms` for `target` (the lit ship's key and current spot) and
    /// returns the beam's end. No target clears the beam; a first target is lit at once; a
    /// new key glides from where the beam is; the same key follows the ship's spot.
    pub fn step(
        state: &mut Option<Glide>,
        target: Option<(u64, (i32, i32))>,
        t_ms: u64,
    ) -> Option<(i32, i32)> {
        let Some((key, spot)) = target else {
            *state = None;
            return None;
        };
        let mut g = match *state {
            Some(g) if g.key == key => g,
            Some(g) => Glide {
                from: g.at,
                key,
                start_ms: t_ms,
                at: g.at,
            },
            None => Glide {
                from: spot,
                key,
                start_ms: t_ms,
                at: spot,
            },
        };
        g.at = glide(g.from, spot, t_ms.saturating_sub(g.start_ms));
        *state = Some(g);
        Some(g.at)
    }
}

/// Paints the pool of light around `target` and the shaft from `lamp` to it.
pub fn paint_spotlight(c: &mut Canvas, view: &View, lamp: (i32, i32), target: (i32, i32)) {
    paint_pool(c, view, target);
    shaft(c, view, lamp, target, radii(view));
}

/// Paints the pool of light around `target` alone, as [`paint_spotlight`] does.
pub fn paint_pool(c: &mut Canvas, view: &View, target: (i32, i32)) {
    pool(c, target, radii(view));
}

/// The pool's reach across and down.
fn radii(view: &View) -> (i32, i32) {
    (view.len(fx(27), 9), view.len(fx(11), 4))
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
