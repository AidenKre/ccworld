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

/// One tick of the 5 fps clock: the time between two steps of the fire.
const STEP_MS: u64 = 200;
/// Steps before the fire repeats: 4 s, which with the smoke's cycle divides the scene
/// clock's wrap.
const STEPS: u64 = 20;
/// The strength of the firelight on the water; beside a flame the hull and sails get half as much again.
const LIGHT: i32 = 86;
/// How long a fire that has just caught takes to reach its full height.
const CATCH_MS: u64 = 1_600;
/// A spark's life in steps; it divides `STEPS`, so the sparks loop with the flames.
const SPARK_STEPS: i32 = 5;
/// One smoke puff's life.
const SMOKE_MS: u64 = 4_000;
/// Flare core, like the alarm lamp.
const CORE: Rgb = Rgb::new(255, 80, 60);
/// Light round the flare.
const FLARE_GLOW: Rgb = Rgb::new(255, 60, 50);
/// The flare's trail while it climbs.
const TRAIL: Rgb = Rgb::new(150, 150, 160);
/// Flame heart, body and edge.
const FLAME: [Rgb; 3] = [
    Rgb::new(255, 214, 110),
    Rgb::new(255, 140, 40),
    Rgb::new(200, 60, 30),
];
/// Smoke.
const SMOKE: Rgb = Rgb::new(90, 94, 104);
/// Firelight on the water, the hull and the sails.
const FIRELIGHT: Rgb = Rgb::new(255, 120, 40);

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

/// Draws the fire of the burning ship `drawn` for an error first seen `error_ms` ago, at
/// scene time `t`, with the hull `bob` rows off its rest line: three clusters of tall flame
/// that stand on the deck and climb the sails to about half their height, a spark and a puff
/// of smoke that rise from each, and firelight on the ship and the water. The light only
/// adds to the picture; flames, sparks and smoke cover what stands behind them, and bare sail
/// shows between the clusters. Draws nothing before `FIRE_FROM_MS`, and the fire grows to
/// full height over `CATCH_MS` after it.
///
/// `drawn` is the ship at rest. The flames, sparks, smoke and the light on the hull and sails
/// ride with the hull, `bob` rows off it; the glow on the water stays on the sea at rest, as
/// the wake does. A ship frozen into the ice does not bob.
///
/// What changes from tick to tick is kept small, because every changed cell is written to
/// the terminal: the firelight is flat, not a smooth fall-off, the feet of the flames stand
/// still on the deck, and each cluster takes a new shape on every second tick, the middle one
/// on the ticks between the outer two, so some flame moves every tick.
pub fn paint_fire(
    c: &mut Canvas,
    view: &View,
    drawn: &DrawnShip,
    bob: i32,
    key: u64,
    error_ms: u64,
    t: Fx,
) {
    if let Some(blaze) = Blaze::of(view, drawn, bob, key, (error_ms, t)) {
        blaze.on_water(c, view);
        blaze.light(c, view);
        blaze.flames(c, view);
    }
}

/// How far into its error a fire is, as far as its size goes: `None` before it catches, and
/// the same from the moment it has grown to its full height.
pub fn fire_age(error_ms: u64) -> Option<u64> {
    (error_ms >= FIRE_FROM_MS).then(|| error_ms.min(FIRE_FROM_MS + CATCH_MS))
}

/// Which of its `STEPS` shapes a fire has at scene time `t`. To the nearest step: a tick's
/// time is rounded down to 1/256 s on its way here, and must not fall back into the step
/// before.
pub fn fire_step(t: Fx) -> usize {
    usize::try_from((clock_ms(t) + STEP_MS / 2) / STEP_MS % STEPS).unwrap_or(0)
}

/// One ship's fire on one tick, in the three parts [`paint_fire`] draws in turn: the glow on
/// the water, which lies on the sea; the light on the ship; and the flames, sparks and smoke.
/// The two last ride with the hull. The parts only add light or cover what is behind them,
/// so each can be drawn on a picture of its own.
pub struct Blaze {
    /// The three clusters of flame.
    fires: Vec<Fire>,
    /// The strength of the firelight.
    light: i32,
    /// Which step of the fire's loop this is.
    step: i32,
    /// The scene clock in milliseconds.
    ms: u64,
    /// The ship's key, which fixes its noise.
    key: u64,
    /// The waterline at rest, where the glow on the water lies.
    waterline: i32,
}

impl Blaze {
    /// The fire of `drawn`, `bob` rows off its rest line, for the ship `key`, `at.0`
    /// milliseconds into its error at scene time `at.1`; `None` before `FIRE_FROM_MS`.
    pub fn of(view: &View, drawn: &DrawnShip, bob: i32, key: u64, at: (u64, Fx)) -> Option<Blaze> {
        let (error_ms, t) = at;
        let caught = fire_age(error_ms)? - FIRE_FROM_MS;
        let ms = clock_ms(t);
        let step = i32::try_from(fire_step(t)).unwrap_or(0);
        let grown = 96 + i32::try_from(caught * 160 / CATCH_MS).unwrap_or(160);
        let k = view.k.max(1);
        // The deck: 6 to 8 rows above the waterline at k = 2, 4 to 6 at k = 1.
        let base = drawn.waterline + bob - view.len(fx(7), 3);
        // From the deck to the top of the sprite: the flames are a share of it, so they climb
        // the sails of a sloop and of a ship alike.
        let rise = (base - (drawn.top + bob)).max(4 * k);
        let fires = (1..=3)
            .map(|point| {
                let roll = hash2(key, point, i32::midpoint(step, point % 2));
                // Per cent of the rise: 40 to 56 at the ends of the box, 48 to 64 in the middle.
                let high =
                    40 + 8 * i32::from(point == 2) + 4 * i32::try_from(roll % 5).unwrap_or(0);
                Fire {
                    x: drawn.x0 + (drawn.x1 - drawn.x0) * point / 4,
                    base,
                    tall: (rise * high * grown / 25_600).max(2),
                    full: rise * (52 + 8 * i32::from(point == 2)) * grown / 25_600,
                    roll,
                    point,
                }
            })
            .collect();
        Some(Blaze {
            fires,
            light: LIGHT * grown / 256,
            step,
            ms,
            key,
            waterline: drawn.waterline,
        })
    }

    /// The glow on the water under each cluster, on the sea at rest.
    pub fn on_water(&self, c: &mut Canvas, view: &View) {
        for f in &self.fires {
            // The streak on the water shifts on every fourth tick: water glints slower than
            // flame.
            let glint = hash2(self.key, f.point, -1 - self.step / 4);
            water_glow(c, view, (f.x, self.waterline), self.light, glint);
        }
    }

    /// The firelight on the hull and the sails.
    pub fn light(&self, c: &mut Canvas, view: &View) {
        for f in &self.fires {
            // Two discs, a third and two thirds of the way up, so the sails above the deck
            // catch the glow as well as the hull.
            for third in [1, 2] {
                let at = (f.x, f.base - f.full * third / 3);
                firelight(c, at, view.len(fx(7), 3), self.light * 3 / 4);
            }
        }
    }

    /// The smoke, the flames and the sparks.
    pub fn flames(&self, c: &mut Canvas, view: &View) {
        let k = view.k.max(1);
        for f in &self.fires {
            // A puff moves on every second tick, each fire's on its own tick, a second apart.
            let lag = u64::from(f.point.unsigned_abs());
            let beat = (self.ms + STEP_MS / 2 + lag * STEP_MS) / (2 * STEP_MS) * 2 * STEP_MS;
            smoke(c, view, (f.x, f.base - f.full), beat + lag * 1_000);
        }
        for f in &self.fires {
            // Two lower tongues stand beside the main one, three fifths and two fifths as
            // high, so a cluster is a ragged crown and not a column: the inner one leans
            // towards the middle of the ship's box and the other away from it.
            let side = if f.point == 2 { -1 } else { 1 };
            let (reach, wide) = (k + 1, k);
            let (inner, outer) = ((f.tall * 3 / 5).max(1), (f.tall * 2 / 5).max(1));
            let bend = k + f.tall / 12;
            let tongues = [
                (-side * reach, outer, f.roll >> 16, wide / 2),
                (side * reach, inner, f.roll >> 12, wide / 2),
                (0, f.tall, f.roll >> 8, wide),
            ];
            for (dx, tall, roll, wide) in tongues {
                flame(c, (f.x + dx, f.base), (wide, tall), lean(roll, bend));
            }
            let seed = hash2(self.key, f.point, i32::MAX);
            spark(c, k, (f.x, f.base - f.full), seed, self.step);
        }
    }
}

/// Firelight on what stands within `r` pixels of `at`, a flame's middle: a bright disc of
/// half that radius inside a dim one. The two are flat, not a smooth fall-off, so that the
/// cells round a flame share their colours and cost little to write when the ship bobs.
fn firelight(c: &mut Canvas, at: (i32, i32), r: i32, light: i32) {
    for dy in -r..=r {
        for dx in -r..=r {
            let d2 = dx * dx + dy * dy;
            if d2 <= r * r {
                let near = 4 * d2 <= r * r;
                let a = if near { light * 3 / 2 } else { light / 2 };
                c.add(at.0 + dx, at.1 + dy, FIRELIGHT, alpha(a));
            }
        }
    }
}

/// One of the three clusters of flame on a burning ship, this tick.
struct Fire {
    /// The column its main tongue stands on.
    x: i32,
    /// The row it stands on: the deck.
    base: i32,
    /// How many rows high the main tongue is this tick.
    tall: i32,
    /// The height the smoke and sparks leave from, the same every tick.
    full: i32,
    /// This tick's noise for the cluster.
    roll: u32,
    /// Which cluster: 1 at the left end of the box, 3 at the right end.
    point: i32,
}

/// How far a tongue's tip leans, in pixels: `k` to the left, not at all, or `k` to the right.
fn lean(roll: u32, k: i32) -> i32 {
    (i32::try_from(roll % 3).unwrap_or(1) - 1) * k
}

/// One tongue of flame standing on `foot`: `size` is how many pixels it reaches to each side
/// at its foot and how many rows high it is. It narrows quickly at first and then drags out to
/// one pixel at its tip, which leans `lean` pixels aside: the lower third stands upright and
/// only the rest bends, so the foot does not need rewriting when the tongue sways. Gold at the
/// foot, orange above it, red at the edge and the tip.
fn flame(c: &mut Canvas, foot: (i32, i32), size: (i32, i32), lean: i32) {
    let (wide, tall) = size;
    let upright = tall / 3;
    for i in 0..tall {
        let left = tall - i;
        let half = (wide * left * (tall + left) + tall * tall) / (2 * tall * tall);
        let mid = foot.0 + lean * (i - upright).max(0) / (tall - upright);
        for dx in -half..=half {
            let outer = i32::from(2 * dx.abs() > half);
            // Gold in the lowest fifth, orange to three fifths, red above.
            let heat = i * 5 / tall;
            let cool = i32::from(heat > 0) + i32::from(heat > 2) + outer;
            let tier = usize::try_from(cool.min(2)).unwrap_or(2);
            c.set(mid + dx, foot.1 - i, FLAME[tier]);
        }
    }
}

/// A spark that leaves `from`, climbs `2 * k` pixels a step on the wind and cools from orange
/// to red before it dies. `seed` sets where in its life it is and how it drifts.
fn spark(c: &mut Canvas, k: i32, from: (i32, i32), seed: u32, step: i32) {
    let age = (step + i32::try_from(seed & 7).unwrap_or(0)) % SPARK_STEPS;
    let drift = i32::try_from(seed >> 8 & 3).unwrap_or(0) - 1;
    let x = from.0 + drift * k + age * k / 2;
    let y = from.1 - (1 + 2 * age) * k;
    let colour = FLAME[if age < 2 { 1 } else { 2 }];
    c.blend(x, y, colour, alpha(240 - 44 * age));
}

/// Firelight on the water below `at`, a point on the waterline: a flat ellipse of strength
/// `light` that fades out from the waterline, and a broken streak of brighter dashes down its
/// middle that `roll` shifts from tick to tick, so the reflection shimmers.
fn water_glow(c: &mut Canvas, view: &View, at: (i32, i32), light: i32, roll: u32) {
    let r = view.len(fx(8), 3);
    for dy in 1..=r {
        for dx in -2 * r..=2 * r {
            let d2 = dx * dx / 4 + dy * dy;
            if d2 <= r * r {
                let a = alpha(light * (r * r - d2) / (r * r));
                c.add(at.0 + dx, at.1 + dy, FIRELIGHT, a);
            }
        }
    }
    for dy in (2..r).step_by(2) {
        let shift = i32::try_from(roll >> (dy & 15) & 3).unwrap_or(0) - 1;
        let half = (r - dy) / 4;
        let a = alpha(light * (r - dy) / r);
        for dx in -half..=half {
            c.add(at.0 + shift * view.k + dx, at.1 + dy, FLAME[1], a);
        }
    }
}

/// One puff of smoke `ms` into its life: it leaves `from`, rises and drifts downwind over
/// `SMOKE_MS`, spreading from a dot to a round cloud as it thins to nothing.
fn smoke(c: &mut Canvas, view: &View, from: (i32, i32), ms: u64) {
    let age = i32::try_from(ms % SMOKE_MS * 256 / SMOKE_MS).unwrap_or(0);
    let left = from.0 + view.len(fx(6), 2) * age / 256;
    let foot = from.1 - view.len(fx(16), 5) * age / 256;
    let size = view.k.max(1) * (256 + 2 * age) / 256;
    // In over the first eighth of its life, so a puff does not pop into being.
    let thick = alpha(130 * (8 * age).min(256) / 256 * (256 - age) / 256);
    for dy in 0..size {
        for dx in 0..size {
            let corner = (dx == 0 || dx == size - 1) && (dy == 0 || dy == size - 1);
            if size < 3 || !corner {
                c.blend(left + dx, foot - dy, SMOKE, thick);
            }
        }
    }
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
