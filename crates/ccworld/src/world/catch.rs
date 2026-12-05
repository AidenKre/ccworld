//! The catch: tokens per second as fish splashing round a ship and its dories and gulls
//! wheeling above its masts, at three coarse levels (1 slow, 2 steady, 3 heavy).
//!
//! Must not know: sessions, files, cells, where a level comes from.

#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

use super::canvas::Canvas;
use super::fixed::{Fx, TAU, cos, fx, mul, round, sin};
use super::fleet_draw::{DrawnShip, ShipDraw};
use super::geo::{View, land};
use super::rng::hash2;

/// Gulls circling above a ship, by catch level.
pub const GULLS: [usize; 4] = [0, 1, 2, 4];
/// Fish slots round a ship, by catch level.
pub const FISH: [usize; 4] = [0, 1, 3, 6];

/// A gull circles once in 8 s. Every period here is counted in 200 ms ticks (`tick`) and
/// divides the scene clock's wrap.
pub(crate) const TURN_TICKS: u64 = 40;
/// A gull moves along its circle in steps this long, and its wings change shape at every
/// second step: the benchmark's twelve working ships have 24 gulls, and moving and flapping
/// every 0.4 s cost 1,300 bytes a frame against a 40 KB budget. It divides the turn.
pub(crate) const GULL_STEP_TICKS: u64 = 8;
/// A fish slot repeats every 8 s: every 4 s cost the benchmark 800 bytes a frame.
pub(crate) const FISH_TICKS: u64 = 40;
/// A fish slot repeats every 4 s at the heaviest level.
pub(crate) const HEAVY_FISH_TICKS: u64 = 20;
/// A fish shows for four ticks of its cycle.
pub(crate) const SHOW_TICKS: u64 = 4;

/// The gulls' feathers, drawn at 0.9.
const GULL: Rgb = Rgb::new(236, 238, 242);
/// A fish's silver.
pub(crate) const FISH_SILVER: Rgb = Rgb::new(200, 214, 230);
/// Spray round a splash.
const SPRAY: Rgb = Rgb::new(236, 242, 250);
/// The scale from which a gull's wings are five pixels wide, 0.7 in 1/256.
const WIDE_WINGS: Fx = 179;

/// One ship's catch to draw.
pub struct CatchAt<'a> {
    /// Where the ship was drawn.
    pub drawn: &'a DrawnShip,
    /// The screen point of each dory the ship has out, from `paint_dories`.
    pub dories: &'a [(i32, i32)],
    /// The ship's stable key, which fixes where its fish rise.
    pub key: u64,
    /// The catch level, 0 to 3; more counts as 3.
    pub level: u8,
}

/// 200 ms ticks since the scene clock began, as the art's frames fall on them.
fn tick(t: Fx) -> u64 {
    (u64::try_from(t).unwrap_or(0) + 1) * 5 / 256
}

/// The level as an index into `GULLS` and `FISH`.
fn slot(level: u8) -> usize {
    usize::from(level.min(3))
}

/// Draws the catch of every ship after all of them, so a nearer ship does not hide it.
/// `drawn` and `dories` are in `ships` order.
pub fn paint_catch(
    c: &mut Canvas,
    view: &View,
    ships: &[ShipDraw],
    drawn: &[DrawnShip],
    dories: &[Vec<(i32, i32)>],
    t: Fx,
) {
    for ((ship, drawn), dories) in ships.iter().zip(drawn).zip(dories) {
        let at = CatchAt {
            drawn,
            dories,
            key: ship.key,
            level: ship.fx.catch,
        };
        paint_fish(c, view, &at, t);
        paint_gulls(c, view, &at, t);
    }
}

/// Draws the fish splashing round the ship and its dories at scene time `t` (1/256 s).
pub fn paint_fish(c: &mut Canvas, view: &View, at: &CatchAt, t: Fx) {
    fish(view, at, t, &mut |x, y, col, a| c.blend(x, y, col, a));
}

/// Draws the gulls circling above the ship at scene time `t` (1/256 s).
pub fn paint_gulls(c: &mut Canvas, view: &View, at: &CatchAt, t: Fx) {
    gulls(view, at, t, &mut |x, y| c.blend(x, y, GULL, 230));
}

/// Calls `plot` for each pixel of each gull.
fn gulls(view: &View, at: &CatchAt, t: Fx, plot: &mut dyn FnMut(i32, i32)) {
    let count = GULLS[slot(at.level)];
    let hull = at.drawn;
    let (cx, cy) = (
        i32::midpoint(hull.x0, hull.x1),
        hull.top - view.len(fx(6), 1),
    );
    let now = tick(t);
    let step = now % TURN_TICKS / GULL_STEP_TICKS;
    let along = i32::try_from(step * GULL_STEP_TICKS).unwrap_or(0);
    let wings: &[(i32, i32)] = if step % 2 == 1 {
        &[(-1, 0), (0, 0), (1, 0)]
    } else if view.s >= WIDE_WINGS {
        &[(-2, 0), (-1, -1), (0, 0), (1, -1), (2, 0)]
    } else {
        &[(-1, -1), (0, 0), (1, -1)]
    };
    for i in 0..count {
        let nth = i32::try_from(i).unwrap_or(0);
        let share = TAU * nth / i32::try_from(count).unwrap_or(1);
        let angle = TAU * along / i32::try_from(TURN_TICKS).unwrap_or(1) + share;
        let across = view.len(fx(10 + 3 * nth), 4);
        let gull = (
            cx + round(mul(fx(across), cos(angle))),
            cy + round(mul(fx(across / 3), sin(angle))),
        );
        for (dx, dy) in wings {
            plot(gull.0 + dx, gull.1 + dy);
        }
    }
}

/// Whether `(x, y)` is open sea.
fn open_sea(view: &View, x: i32, y: i32) -> bool {
    let (wx, wy) = view.to_world(x, y);
    view.on_sea_row(y) && land(wx, wy).is_none()
}

/// Where a fish rises for hash `h`: by a dory when the ship has some out, otherwise on the
/// water near the hull.
fn place(view: &View, at: &CatchAt, h: u32) -> (i32, i32) {
    if !at.dories.is_empty() && h & 1 == 0 {
        let (x, y) = at.dories[(h >> 1) as usize % at.dories.len()];
        return (x - 1, y + 6);
    }
    let r = view.len(fx(30), 6);
    let dx = i32::try_from((h >> 8) % u32::try_from(2 * r + 1).unwrap_or(1)).unwrap_or(0) - r;
    let dy = i32::try_from((h >> 20) % u32::try_from((r / 2).max(1)).unwrap_or(1)).unwrap_or(0);
    (
        i32::midpoint(at.drawn.x0, at.drawn.x1) + dx,
        at.drawn.waterline + 1 + dy,
    )
}

/// A splash ring on the water at `at`.
fn ring(at: (i32, i32), plot: &mut dyn FnMut(i32, i32, Rgb, u16)) {
    let (x, y) = at;
    plot(x - 1, y, FISH_SILVER, 256);
    plot(x + 1, y, FISH_SILVER, 256);
    plot(x, y + 1, SPRAY, 160);
}

/// Calls `plot` for each pixel of each fish showing now.
fn fish(view: &View, at: &CatchAt, t: Fx, plot: &mut dyn FnMut(i32, i32, Rgb, u16)) {
    let cycle = if at.level >= 3 {
        HEAVY_FISH_TICKS
    } else {
        FISH_TICKS
    };
    for i in 0..FISH[slot(at.level)] {
        let nth = i32::try_from(i).unwrap_or(0);
        let on = tick(t) + u64::from(hash2(at.key, nth, 0)) % cycle;
        let step = on % cycle;
        if step >= SHOW_TICKS {
            continue;
        }
        let noise = hash2(at.key, nth, i32::try_from(on / cycle).unwrap_or(0) + 1);
        let (x, y) = place(view, at, noise);
        if ![x - 2, x, x + 4].iter().all(|&px| open_sea(view, px, y)) {
            continue;
        }
        match step {
            0 => ring((x, y), plot),
            1 => {
                plot(x, y - 1, FISH_SILVER, 256);
                plot(x + 1, y - 2, FISH_SILVER, 256);
            }
            2 => {
                plot(x + 1, y - 3, FISH_SILVER, 256);
                plot(x + 2, y - 3, FISH_SILVER, 256);
                plot(x + 3, y - 2, FISH_SILVER, 256);
            }
            _ => {
                plot(x + 4, y - 1, FISH_SILVER, 256);
                ring((x + 4, y), plot);
            }
        }
    }
}
