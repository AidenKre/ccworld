//! The look of an errored ship: a red flare that rises and falls, then flames, smoke and a
//! glow on the water that burn where the ship lies until the session works again.
//!
//! Must not know: sessions, files, cells, how a ship's own sprite is drawn.

#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

use super::canvas::Canvas;
use super::fixed::{Fx, ONE, fx, mul};
use super::fleet_draw::DrawnShip;
use super::geo::View;
use super::rng::hash2;

/// How long the flare climbs, in milliseconds.
pub const FLARE_RISE_MS: u64 = 1_200;
/// How long the flare then sinks and fades, in milliseconds.
pub const FLARE_FALL_MS: u64 = 2_400;
/// How long after the error the fire catches, as the flare peaks.
pub const FIRE_FROM_MS: u64 = 800;

/// The flames change height this often; ten steps are one 4 s cycle, which with the smoke's
/// cycle divides the scene clock's wrap.
const STEP_MS: u64 = 400;
/// One smoke puff's life.
const SMOKE_MS: u64 = 4_000;
/// Flare core, like the alarm lamp.
const CORE: Rgb = Rgb::new(255, 80, 60);
/// Light round the flare.
const FLARE_GLOW: Rgb = Rgb::new(255, 60, 50);
/// The flare's trail while it climbs.
const TRAIL: Rgb = Rgb::new(150, 150, 160);
/// Flame base, body and tip.
const FLAME: [Rgb; 3] = [
    Rgb::new(255, 214, 110),
    Rgb::new(255, 140, 40),
    Rgb::new(200, 60, 30),
];
/// Smoke.
const SMOKE: Rgb = Rgb::new(90, 94, 104);
/// Firelight on the water.
const WATER_GLOW: Rgb = Rgb::new(255, 120, 40);

/// Milliseconds on the scene clock for `t`, which is in 1/256 s.
fn clock_ms(t: Fx) -> u64 {
    u64::try_from(t).unwrap_or(0) * 1000 / 256
}

/// An ease-out from 0 to `ONE` over `0..=ONE`: the second half of a smoothstep.
fn ease_out(u: Fx) -> Fx {
    let v = i32::midpoint(ONE, u);
    2 * mul(mul(v, v), 3 * ONE - 2 * v) - ONE
}

/// A blend strength from an `i32` that may stray outside `0..=256`.
fn alpha(a: i32) -> u16 {
    u16::try_from(a.clamp(0, 256)).unwrap_or(0)
}

/// Draws the flames, smoke and water glow of the burning ship `drawn` for an error first seen
/// `error_ms` ago, at scene time `t`. Adds to the picture and never removes a sprite pixel,
/// except where a flame or puff stands. Draws nothing before `FIRE_FROM_MS`.
pub fn paint_fire(c: &mut Canvas, view: &View, drawn: &DrawnShip, key: u64, error_ms: u64, t: Fx) {
    if error_ms < FIRE_FROM_MS {
        return;
    }
    let ms = clock_ms(t);
    let step = i32::try_from(ms / STEP_MS % 10).unwrap_or(0);
    let base = drawn.waterline - view.len(fx(5), 2);
    let size = view.k.max(1);
    for point in 1..=3 {
        let x = drawn.x0 + (drawn.x1 - drawn.x0) * point / 4;
        water_glow(c, view, x, drawn.waterline);
        let tall = 2 + i32::try_from(hash2(key, point, step) % 4).unwrap_or(0);
        for i in 0..tall {
            let tier = usize::try_from(i * 3 / tall).unwrap_or(0);
            c.hline(x, x + size - 1, base - i, FLAME[tier], 256);
        }
        let life = ms + u64::from(point.unsigned_abs()) * 1_000;
        smoke(c, view, (x, base - tall), life);
    }
}

/// Firelight on the water below `x`, a flat ellipse that fades out from the waterline.
fn water_glow(c: &mut Canvas, view: &View, x: i32, waterline: i32) {
    let r = view.len(fx(8), 3);
    for dy in 1..=r {
        for dx in -2 * r..=2 * r {
            let d2 = dx * dx / 4 + dy * dy;
            if d2 <= r * r {
                c.add(
                    x + dx,
                    waterline + dy,
                    WATER_GLOW,
                    alpha(90 * (r * r - d2) / (r * r)),
                );
            }
        }
    }
}

/// One puff of smoke that rises from `from` and fades over `SMOKE_MS`, `ms` into its life.
fn smoke(c: &mut Canvas, view: &View, from: (i32, i32), ms: u64) {
    let u = i32::try_from(ms % SMOKE_MS * 256 / SMOKE_MS).unwrap_or(0);
    let y = from.1 - view.len(fx(14), 4) * u / 256;
    let size = view.k.max(1);
    c.rect(
        (from.0, y),
        (from.0 + size - 1, y + size - 1),
        SMOKE,
        alpha(120 * (256 - u) / 256),
    );
}

/// Draws the flare of the ship `drawn` for an error first seen `error_ms` ago: up from the
/// top of its box, then down and out. Draws nothing once it has faded.
pub fn paint_flare(c: &mut Canvas, view: &View, drawn: &DrawnShip, error_ms: u64) {
    if error_ms >= FLARE_RISE_MS + FLARE_FALL_MS {
        return;
    }
    let x = i32::midpoint(drawn.x0, drawn.x1);
    let rise = view.len(fx(36), 12);
    let (lift, fade) = if error_ms < FLARE_RISE_MS {
        let u = i32::try_from(error_ms * 256 / FLARE_RISE_MS).unwrap_or(0);
        (rise * ease_out(u) / ONE, 256)
    } else {
        let u = i32::try_from((error_ms - FLARE_RISE_MS) * 256 / FLARE_FALL_MS).unwrap_or(0);
        (rise - view.len(fx(10), 4) * u / ONE, 256 - u)
    };
    let y = drawn.top - lift;
    if error_ms < FLARE_RISE_MS {
        let n = view.len(fx(10), 3);
        for i in 1..=n.min(drawn.top - y) {
            c.blend(x, y + i, TRAIL, alpha(70 * (n + 1 - i) / (n + 1)));
        }
    }
    c.glow(
        (x, y),
        FLARE_GLOW,
        view.len(fx(6), 3),
        alpha(fade * 140 / 256),
    );
    let size = view.k.max(1);
    c.rect((x, y), (x + size - 1, y + size - 1), CORE, alpha(fade));
}
