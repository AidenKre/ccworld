//! Gallery entries for the whole harbour picture as the main loop paints it: ten seconds of
//! ambient motion, and the plan-limit alarm.
//!
//! Must not know: sessions, or how any layer is painted beyond `Scene`'s calls.

use super::{Entry, RgbFrame};
use crate::world::canvas::Canvas;
use crate::world::effects::ShipFx;
use crate::world::fixed::fx;
use crate::world::fleet_draw::ShipDraw;
use crate::world::scene::{Scene, SceneInput};
use crate::world::ship::{FLAG_BLOCKED, LANTERN_DONE, Rig, Sails, ShipLook};

/// Frames per second: the main loop's rate.
const FPS: u16 = 5;
/// Ten seconds of the loop.
const TICK_FRAMES: u64 = 50;
/// A second of the calm lamp before the alarm.
const CALM_FRAMES: u64 = 5;
/// One whole eight-second turn of the alarm beam.
const ALARM_FRAMES: u64 = 40;
/// The ship the spotlight is on: the waiting ship by the pier.
const SPOT: usize = 1;

/// What a ship is doing, as far as its looks go.
#[derive(Clone, Copy)]
enum Doing {
    /// Under full sail with a wake.
    Working,
    /// Waiting with a signal flag.
    Waiting,
    /// At anchor, sails furled.
    Resting,
}

/// The art's fleet: (world x, world y, rig, what it is doing, faces left).
const FLEET: [(i32, i32, Rig, Doing, bool); 10] = [
    (38, 88, Rig::Ship, Doing::Waiting, false),
    (174, 138, Rig::Brig, Doing::Waiting, false),
    (110, 22, Rig::Sloop, Doing::Resting, false),
    (240, 40, Rig::Brig, Doing::Working, false),
    (264, 118, Rig::Brig, Doing::Resting, true),
    (0, 152, Rig::Ship, Doing::Working, false),
    (292, 150, Rig::Brig, Doing::Working, false),
    (-22, 98, Rig::Sloop, Doing::Resting, false),
    (-72, 178, Rig::Sloop, Doing::Working, false),
    (352, 186, Rig::Brig, Doing::Working, true),
];

/// Whether some tick of `scene-tick` can show the tick before it: the snow of `level`, the sea,
/// the flags' hoist and ripple and the hulls' bob, at the bob's `rate`, all rest together. The
/// flags are those of `FLEET`. Every level but off drifts at every tick.
#[cfg(test)]
pub(super) fn tick_holds(
    rate: crate::world::fixed::Fx,
    level: crate::world::snowfall::Snow,
) -> bool {
    use super::holds::{bobs, has_held_tick, runs_until, steps_every};
    use crate::world::fleet_draw::{HOIST_MS, RIPPLE_MS};
    use crate::world::scene::SEA_STEP_S;
    let ms = 1000 / u64::from(FPS);
    let phases = fleet().iter().map(|s| s.phase).collect();
    let snow = |_: u64| level != crate::world::snowfall::Snow::Off;
    let sea = steps_every(ms, SEA_STEP_S * 1000, 0);
    let ripple = steps_every(ms, RIPPLE_MS.unsigned_abs(), RIPPLE_MS.unsigned_abs() / 4);
    let hoist = runs_until(ms, HOIST_MS.unsigned_abs());
    let bob = bobs(rate, 1, phases, ms);
    has_held_tick(TICK_FRAMES, &[&snow, &sea, &ripple, &hoist, &bob])
}

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "scene-tick",
            title: "Scene tick",
            what_it_shows: "The whole harbour at the coarse size for ten seconds at the main \
                loop's five frames a second: the sea and aurora step every 4 seconds (at 4 \
                and 8), the snow at every frame, the ships bob, and the spotlight rests on \
                a waiting ship.",
            check: &[
                "the island, its snow, the harbour and the lighthouse never move or flicker",
                "the aurora and the swell change only at 4 and 8 seconds, in small steps",
                "the snow falls a little at every frame, none holds still; the ships bob",
                "the spotlight beam runs from the lamp to the waiting brig by the pier and stays on it",
                "the ships bob gently and nothing is drawn over the top rows of the sky",
            ],
            fps: FPS,
            scale: 3,
            frames: tick,
        },
        Entry {
            name: "scene-alarm",
            title: "Scene alarm",
            what_it_shows: "The same harbour for a calm second, then the plan limit's alarm for \
                one whole eight-second turn of its beam.",
            check: &[
                "the lamp is warm for the first second, then turns a steady red",
                "two opposite red shafts jump round in sixteen steps, one every half second, once over the island and the sea",
                "everything else, the ships, the spotlight, the sea and the snow, goes on as before",
            ],
            fps: FPS,
            scale: 3,
            frames: alarm,
        },
    ]
}

/// The look of a ship that is `doing` this.
fn look(rig: Rig, doing: Doing, seed: u64) -> ShipLook {
    ShipLook {
        rig,
        sails: match doing {
            Doing::Working => Sails::Set,
            Doing::Waiting => Sails::Half,
            Doing::Resting => Sails::Furled,
        },
        ports_lit: 150,
        ports_red: false,
        flag: matches!(doing, Doing::Waiting).then_some(FLAG_BLOCKED),
        masthead: matches!(doing, Doing::Resting).then_some(LANTERN_DONE),
        seed,
    }
}

/// The fleet to draw.
fn fleet() -> Vec<ShipDraw> {
    let mut seed = 0;
    FLEET
        .iter()
        .map(|&(x, y, rig, doing, mirror)| {
            seed += 1;
            ShipDraw {
                look: look(rig, doing, seed),
                x: fx(x),
                y: fx(y),
                mirror,
                wake: matches!(doing, Doing::Working),
                cable: matches!(doing, Doing::Resting),
                phase: 300 * i32::try_from(seed).unwrap_or(0),
                key: seed,
                fx: ShipFx::default(),
            }
        })
        .collect()
}

/// The whole canvas as a frame.
fn whole(c: &Canvas) -> RgbFrame {
    RgbFrame {
        width: u16::try_from(c.width()).unwrap_or(0),
        height: u16::try_from(c.height()).unwrap_or(0),
        px: c.pixels().to_vec(),
    }
}

/// `n` frames at five a second from `t_ms` 0, with the alarm on from frame `alarm_from`.
fn frames(n: u64, alarm_from: u64) -> Vec<RgbFrame> {
    let mut scene = Scene::new(1);
    let ships = fleet();
    (0..n)
        .map(|i| {
            let input = SceneInput {
                t_ms: i * 200,
                ships: &ships,
                spotlight: Some(SPOT),
                alarm: i >= alarm_from,
                ice: 0,
            };
            whole(scene.paint(&input).0)
        })
        .collect()
}

/// Ten seconds of ambient motion.
fn tick() -> Vec<RgbFrame> {
    frames(TICK_FRAMES, u64::MAX)
}

/// A calm second, then a whole turn of the alarm.
fn alarm() -> Vec<RgbFrame> {
    frames(CALM_FRAMES + ALARM_FRAMES, CALM_FRAMES)
}

#[cfg(test)]
mod tests {
    use super::{ALARM_FRAMES, CALM_FRAMES, TICK_FRAMES, alarm, tick, tick_holds};
    use crate::world::fleet_draw::BOB_RATE;
    use crate::world::snowfall::Snow;

    #[test]
    fn the_tick_holds_when_the_bob_leaves_a_tick_to_the_slow_layers_and_the_snow_is_off() {
        assert!(tick_holds(BOB_RATE, Snow::Off));
        // A bob fast enough to move a hull on every tick leaves no tick held.
        assert!(!tick_holds(3_000, Snow::Off));
    }

    #[test]
    fn no_tick_is_held_while_any_snow_drifts() {
        for level in [Snow::Light, Snow::Normal, Snow::Heavy, Snow::ExtraHeavy] {
            assert!(!tick_holds(BOB_RATE, level), "{level:?}");
        }
    }

    #[test]
    fn the_tick_shows_ten_seconds_with_the_sea_stepping_at_four() {
        let frames = tick();
        assert_eq!(frames.len(), usize::try_from(TICK_FRAMES).unwrap_or(0));
        let changed = |a: usize, b: usize| {
            let (p, q) = (&frames[a].px, &frames[b].px);
            p.iter().zip(q).filter(|(x, y)| x != y).count()
        };
        // 3.6 s to 3.8 s moves only the ships and the snow; 3.8 s to 4 s also steps the sea.
        let (a, b, c) = (changed(17, 18), changed(18, 19), changed(19, 20));
        assert!(b > 0, "the ships bob");
        assert!(c > 4 * b, "the sea steps at 4 s: {a} {b} {c}");
        assert!(a < 2 * b, "the sea holds at 3.6 s: {a} {b} {c}");
    }

    #[test]
    fn the_alarm_starts_after_a_calm_second_and_turns_once() {
        let frames = alarm();
        assert_eq!(
            frames.len(),
            usize::try_from(CALM_FRAMES + ALARM_FRAMES).unwrap_or(0)
        );
        // Red light over the blue night: how far red rises above green, over the frame.
        let red = |f: &super::RgbFrame| -> u32 {
            f.px.iter()
                .map(|p| u32::from(p.r.saturating_sub(p.g)))
                .sum()
        };
        let calm = usize::try_from(CALM_FRAMES).unwrap_or(0);
        let before = red(&frames[calm - 1]);
        for f in &frames[calm..] {
            assert!(red(f) > before + 2_000, "{} vs {before}", red(f));
        }
        assert!(
            red(&frames[calm - 2]).abs_diff(before) < 500,
            "calm stays calm"
        );
    }
}
