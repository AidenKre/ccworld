//! Snowfall: a field of flakes that is a function of `floor(t / 0.8 s)`, so it changes only
//! once every 0.8 s and keeps the changed-cell count of an ambient frame small.
//!
//! Must not know: sessions, files, cells.

use ccworld_term::Rgb;

use super::backdrop::FULL_DENSITY_PIXELS;
use super::canvas::Canvas;
use super::fixed::{Fx, fx, mul, round, sin};
use super::geo::View;
use super::rng::hash2;

#[cfg(test)]
mod tests;

/// Milliseconds the flakes hold still between steps; it divides the scene clock's period.
/// Every step moves every flake, so this sets how many frames the snow changes.
pub const SNOW_STEP_MS: i64 = 800;
/// How far a flake moves in a step, as milliseconds at its speed: half a step, so the snow
/// falls at half its speed in the art and each step stays a small jump.
const DRIFT_MS: i64 = 400;
/// Small and large flakes in a picture of 272 x 160 pixels, about a quarter of the art's 936.
pub const FLAKES_PER_K2: u32 = 240;
/// Of those, the large 2 by 2 ones.
const LARGE_PER_K2: u32 = 10;
/// Flake colour.
const FLAKE: Rgb = Rgb::new(236, 240, 248);
/// Seed of the flake field.
const SEED: u64 = 0x5eed_0f5a;
/// Rows kept clear of flakes at the top (the sky).
const TOP: i32 = 4;

/// What distinguishes one kind of flake.
struct Kind {
    /// Sway amplitude in pixels at k = 1.
    sway: i32,
    /// Sway rate in radians per second, in `Fx`.
    rate: Fx,
    /// Fall speed in pixels per second at k = 1, in `Fx`, before the per-flake extra.
    speed: i64,
    /// Whether brighter flakes fall faster.
    shaded: bool,
}

/// The flakes of `view`, all and the large ones among them: 240 and 10 at 272 x 160 pixels,
/// in proportion to the picture's area up to the swell's full-density area and the same
/// past it, because the flakes cost the most bytes of the frame once the sea is frozen over
/// (record 0063).
pub fn flake_counts(view: &View) -> (u32, u32) {
    let area = u64::try_from(view.w).unwrap_or(0) * u64::try_from(view.h).unwrap_or(0);
    let area = area.min(FULL_DENSITY_PIXELS);
    let scaled = |n: u32| u32::try_from(u64::from(n) * area / (272 * 160)).unwrap_or(u32::MAX);
    (scaled(FLAKES_PER_K2), scaled(LARGE_PER_K2))
}

/// Draws the snow of the step `floor(t / SNOW_STEP_MS)`; `t` is seconds in `Fx`.
pub fn paint_snowfall(canvas: &mut Canvas, view: &View, time: Fx) {
    let step = (i64::from(time) * 1000).div_euclid(256 * SNOW_STEP_MS);
    let (total, large) = flake_counts(view);
    let small = Kind {
        sway: 2,
        rate: 230,
        speed: 9 * 256,
        shaded: true,
    };
    let big = Kind {
        sway: 3,
        rate: 179,
        speed: 30 * 256,
        shaded: false,
    };
    for i in 0..total - large {
        let (x, y, a) = flake(view, &small, i, step);
        canvas.blend(x, y, FLAKE, a);
    }
    for i in total - large..total {
        let (x, y, _) = flake(view, &big, i, step);
        canvas.rect((x, y), (x + 1, y + 1), FLAKE, 97);
    }
}

/// Position and strength of flake `i` at `step`: nearer, brighter flakes fall faster.
fn flake(view: &View, kind: &Kind, i: u32, step: i64) -> (i32, i32, u16) {
    let id = i32::try_from(i).unwrap_or(0);
    let draw = |n: i32| i64::from(hash2(SEED, id, n));
    let a = 64 + u16::try_from(draw(2) % 167).unwrap_or(0);
    let span = i64::from(view.bottom - TOP);
    let extra = if kind.shaded {
        14 * i64::from(a) + i64::from(i % 5) * 256
    } else {
        0
    };
    // Speeds are in 1/256 pixel per second.
    let fall = (kind.speed + extra) * i64::from(view.k) * step * DRIFT_MS / (1000 * 256);
    let y = TOP + i32::try_from((draw(1) % span + fall) % span).unwrap_or(0);
    let secs = i32::try_from(step * DRIFT_MS * 256 / 1000).unwrap_or(0);
    let phase = mul(secs, kind.rate) + fx(id);
    let sway = round(mul(fx(kind.sway * view.k), sin(phase)));
    let x = (i32::try_from(draw(0) % i64::from(view.w)).unwrap_or(0) + sway).rem_euclid(view.w);
    (x, y, a)
}
