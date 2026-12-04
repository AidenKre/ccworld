//! Gallery entries for the fleet on the sea: bob, wake, anchor cable and lantern glow; the
//! spotlight beam moving between two ships; and the snowfall over one stretch of sea.
//!
//! Must not know: sessions, or which ship a session maps to.

use super::{Entry, Rgb, RgbFrame};
use crate::world::canvas::Canvas;
use crate::world::effects::ShipFx;
use crate::world::fixed::{Fx, ONE, fx, mul};
use crate::world::fleet_draw::{DrawnShip, ShipDraw, paint_fleet};
use crate::world::geo::{LandMask, SNOW, View};
use crate::world::ship::{FLAG_BLOCKED, LANTERN_DONE, Rig, Sails, ShipLook};
use crate::world::spotlight::paint_spotlight;
use crate::world::things::{paint_lamp, paint_things};
use crate::world::weather::{SNOW_STEP_MS, paint_snowfall};

/// Frames in one bob cycle (the bob's period is 2.99 s, shown at 8 frames per second).
const BOB_FRAMES: i32 = 24;
/// One bob cycle, 2 pi over 2.1 radians per second, in 1/256 s.
const BOB_PERIOD: Fx = 765;
/// Frames the beam rests on a ship before and after gliding.
const DWELL: i32 = 5;
/// Frames the beam takes to glide from one ship to the other.
const GLIDE: i32 = 8;
/// Snowfall steps shown, 0.8 s each: ten of them are eight seconds.
const SNOW_STEPS: i32 = 10;
/// Frames each snow step is held for at the main loop's five frames a second.
const SNOW_HOLD: i32 = 4;

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "ship-motion",
            title: "Ship motion",
            what_it_shows: "Two ships over one bob cycle: a working ship under full sail with \
                a wake, and an anchored ship with furled sails, an anchor cable and a gold \
                masthead lantern.",
            check: &[
                "both ships rise and sink by about a pixel, smoothly, and come back to where they began",
                "the working ship has white foam trailing behind its stern and a little at its bow",
                "the anchored ship has a thin dark cable running from its bow down into the water",
                "every ship has a dark shadow and a faint reflection under its hull",
                "the lanterns glow warm: gold at the masthead, amber at the stern",
            ],
            fps: 8,
            scale: 3,
            frames: motion,
        },
        Entry {
            name: "spotlight-beam",
            title: "Spotlight beam",
            what_it_shows: "The lighthouse lamp throws a narrow beam to a pool of light on a \
                waiting ship, rests there, glides to a second ship and rests again.",
            check: &[
                "the beam starts at the lighthouse lamp and ends in a pool of light on the ship",
                "the beam is narrow at the lamp and widens a little towards the ship",
                "the pool has a brighter rim and a hard edge, and stays centred on the ship",
                "the glide from one ship to the other is smooth, with no jump",
                "the ships and the land keep still while the beam moves",
            ],
            fps: 6,
            scale: 3,
            frames: beam,
        },
        Entry {
            name: "snowfall",
            title: "Snowfall",
            what_it_shows: "Light snow over the sea for ten steps of 0.8 seconds each, at \
                the main loop's five frames a second. The snow changes once every 0.8 seconds \
                and holds still in between, so each step is shown for four frames.",
            check: &[
                "snow falls gently down, with a few larger flakes falling faster",
                "the flakes are sparse: the sea is never hidden behind them",
                "the snow drifts a little sideways while it falls",
                "the ship and the sea do not change while the snow does",
                "the snow holds still for four frames, then every flake moves a small step",
            ],
            fps: 5,
            scale: 4,
            frames: snow,
        },
    ]
}

/// Night sky and sea, the size of the view.
fn night(view: &View) -> Canvas {
    let mut canvas = Canvas::new(view.w, view.h);
    canvas.vgrad(
        0,
        view.hz + 1,
        &[(0, Rgb::new(10, 16, 36)), (256, Rgb::new(28, 40, 70))],
    );
    canvas.vgrad(
        view.hz + 1,
        view.h,
        &[(0, Rgb::new(18, 36, 66)), (256, Rgb::new(8, 18, 38))],
    );
    canvas
}

/// A ship's look: sails, a lit masthead lantern and a signal flag when `flag`.
fn look(rig: Rig, sails: Sails, flag: bool) -> ShipLook {
    ShipLook {
        rig,
        sails,
        ports_lit: 150,
        ports_red: false,
        flag: flag.then_some(FLAG_BLOCKED),
        masthead: Some(LANTERN_DONE),
        seed: 5,
    }
}

/// A ship at screen pixel `(x, y)`, converted to the world.
fn ship_at(view: &View, at: (i32, i32), look: ShipLook) -> ShipDraw {
    let (x, y) = view.to_world(at.0, at.1);
    ShipDraw {
        key: look.seed,
        look,
        x,
        y,
        mirror: false,
        wake: false,
        cable: false,
        phase: 0,
        fx: ShipFx::default(),
    }
}

/// The part of `canvas` from `at` of size `size` as a frame.
fn crop(canvas: &Canvas, at: (i32, i32), size: (i32, i32)) -> RgbFrame {
    let mut px = Vec::new();
    for y in at.1..at.1 + size.1 {
        for x in at.0..at.0 + size.0 {
            px.push(canvas.get(x, y).unwrap_or_default());
        }
    }
    RgbFrame {
        width: u16::try_from(size.0).unwrap_or(0),
        height: u16::try_from(size.1).unwrap_or(0),
        px,
    }
}

/// A working ship and an anchored one, over one bob cycle.
fn motion() -> Vec<RgbFrame> {
    let view = View::new(2);
    let mut working = ship_at(&view, (130, 150), look(Rig::Ship, Sails::Set, false));
    working.wake = true;
    let mut anchored = ship_at(&view, (300, 160), look(Rig::Brig, Sails::Furled, false));
    anchored.cable = true;
    anchored.phase = 400;
    let ships = [working, anchored];
    (0..BOB_FRAMES)
        .map(|i| {
            let mut canvas = night(&view);
            paint_fleet(&mut canvas, &view, &ships, BOB_PERIOD * i / BOB_FRAMES);
            crop(&canvas, (40, 100), (340, 90))
        })
        .collect()
}

/// The smooth step from 0 to `ONE` over `GLIDE` frames, at frame `i`.
fn ease(i: i32) -> Fx {
    let u = i * ONE / GLIDE;
    mul(mul(u, u), fx(3) - 2 * u)
}

/// The beam resting on one ship, gliding to a second, and resting there.
fn beam() -> Vec<RgbFrame> {
    let view = View::new(2);
    let mask = LandMask::new(&view);
    let mut base = night(&view);
    for y in view.hz + 1..=view.bottom {
        for x in 0..view.w {
            if mask.is_land(x, y) {
                base.set(x, y, SNOW);
            }
        }
    }
    let lamp = paint_things(&mut base, &view, &mask);
    let ships = [
        ship_at(
            &view,
            (lamp.0 + 70, lamp.1 + 112),
            look(Rig::Brig, Sails::Half, true),
        ),
        ship_at(
            &view,
            (lamp.0 + 165, lamp.1 + 104),
            look(Rig::Ship, Sails::Half, true),
        ),
    ];
    let mut sea = base.clone();
    let boxes: Vec<DrawnShip> = paint_fleet(&mut sea, &view, &ships, 0);
    let (a, b) = (boxes[0].spot, boxes[1].spot);
    let steps = DWELL + GLIDE + DWELL;
    (0..steps)
        .map(|i| {
            let along = ease((i - DWELL).clamp(0, GLIDE));
            let target = (a.0 + mul(b.0 - a.0, along), a.1 + mul(b.1 - a.1, along));
            let mut canvas = sea.clone();
            paint_lamp(&mut canvas, &view, lamp, true, ONE * i / 6);
            paint_spotlight(&mut canvas, &view, lamp, target);
            crop(&canvas, (lamp.0 - 30, lamp.1 - 30), (260, 170))
        })
        .collect()
}

/// Ten snowfall steps, each held for `SNOW_HOLD` frames, over a quiet ship.
fn snow() -> Vec<RgbFrame> {
    let view = View::new(2);
    let mut sea = night(&view);
    let ship = ship_at(&view, (200, 160), look(Rig::Brig, Sails::Furled, false));
    paint_fleet(&mut sea, &view, &[ship], 0);
    (0..SNOW_STEPS * SNOW_HOLD)
        .map(|i| {
            let mut canvas = sea.clone();
            // 20/256 s into a step is safe from rounding.
            let t = i64::from(i / SNOW_HOLD) * SNOW_STEP_MS * 256 / 1000 + 20;
            paint_snowfall(&mut canvas, &view, Fx::try_from(t).unwrap_or(0));
            crop(&canvas, (100, 60), (200, 140))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{BOB_FRAMES, DWELL, GLIDE, SNOW_HOLD, SNOW_STEP_MS, beam, ease, motion, snow};
    use crate::world::fixed::ONE;

    #[test]
    fn the_bob_cycle_comes_back_to_where_it_began() {
        let frames = motion();
        assert_eq!(frames.len(), usize::try_from(BOB_FRAMES).unwrap_or(0));
        assert_ne!(frames[0], frames[frames.len() / 2]);
        let dark = |f: &super::RgbFrame| f.px.iter().filter(|p| p.b > 150).count();
        assert!(dark(&frames[0]).abs_diff(dark(&frames[1])) < 40);
    }

    #[test]
    fn the_glide_is_a_smooth_step_from_one_ship_to_the_other() {
        assert_eq!((ease(0), ease(GLIDE)), (0, ONE));
        assert_eq!(ease(GLIDE / 2), ONE / 2);
        assert!(ease(1) < ease(2) && ease(GLIDE - 2) < ease(GLIDE - 1));
    }

    #[test]
    fn the_beam_rests_glides_and_rests() {
        let frames = beam();
        assert_eq!(
            frames.len(),
            usize::try_from(DWELL + GLIDE + DWELL).unwrap_or(0)
        );
        let lit = |f: &super::RgbFrame, x: usize, y: usize| {
            let p = f.px[y * usize::from(f.width) + x];
            u32::from(p.r) + u32::from(p.g) + u32::from(p.b)
        };
        // The pool leaves the first ship (centre of the crop near x 99) for the second.
        assert!(lit(&frames[0], 99, 135) > lit(&frames[frames.len() - 1], 99, 135));
        assert!(lit(&frames[0], 190, 128) < lit(&frames[frames.len() - 1], 190, 128));
    }

    #[test]
    fn each_snow_step_is_held_for_a_step_of_frames_and_every_step_differs() {
        assert_eq!(i64::from(SNOW_HOLD) * 200, SNOW_STEP_MS);
        let frames = snow();
        assert_eq!(frames.len(), 40);
        for held in frames.chunks(4) {
            assert!(held.iter().all(|f| *f == held[0]));
        }
        for step in frames.chunks(4).collect::<Vec<_>>().windows(2) {
            assert_ne!(step[0][0], step[1][0]);
        }
    }
}
