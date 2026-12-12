//! Gallery entries for the fleet on the sea: bob, wake, anchor cable and lantern glow; the
//! spotlight beam moving between two ships; and the snowfall over one stretch of sea.
//!
//! Must not know: sessions, or which ship a session maps to.

use super::{Entry, Rgb, RgbFrame};
use crate::world::canvas::Canvas;
use crate::world::effects::ShipFx;
use crate::world::fixed::ONE;
use crate::world::fleet_draw::{BOB_PERIOD, ShipDraw, paint_fleet};
use crate::world::geo::{LandMask, SNOW, View};
use crate::world::ship::{FLAG_BLOCKED, LANTERN_DONE, Rig, Sails, ShipLook};
use crate::world::snowfall::{Snow, Snowfall};
use crate::world::spotlight::{Glide, paint_spotlight};
use crate::world::things::{paint_lamp, paint_things};

/// Frames in one bob cycle: the bob's period shown at 8 frames per second.
// Written out, not computed from `BOB_PERIOD`: cargo-mutants mutates a constant's expression,
// and `BOB_PERIOD * 8 * ONE` asked `motion` for two million frames, 190 GB, which ran the CI
// runner out of memory. A test below holds the number to the period.
const BOB_FRAMES: i32 = 32;

/// Frames of snowfall shown, 200 ms apart: forty of them are eight seconds.
const SNOW_FRAMES: i32 = 40;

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
            what_it_shows: "The lighthouse lamp is dark, then lights a blocked ship. A second ship \
                blocks and the beam glides over to it; the first is answered and the beam \
                stays; the second sails off and the beam follows it.",
            check: &[
                "the beam starts at the lighthouse lamp and ends in a pool of light on the ship",
                "the beam glides from the first ship to the second over about a second rather than jumping",
                "the beam only ever lights a blocked ship, and appears on it at once from the dark lamp",
                "when the first ship is answered the beam stays on the second",
                "the beam follows the second ship as it sails, its pool staying centred on the hull",
            ],
            fps: 5,
            scale: 3,
            frames: beam,
        },
        Entry {
            name: "snowfall",
            title: "Snowfall",
            what_it_shows: "Normal snow over the sea for eight seconds, at the main loop's \
                five frames a second. Every flake moves a little at every frame.",
            check: &[
                "snow falls gently down, with a few larger flakes falling faster",
                "the flakes are sparse: the sea is never hidden behind them",
                "the snow drifts a little sideways while it falls",
                "the ship and the sea do not change while the snow does",
                "every flake moves a small step at every frame, none holds still",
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

/// Milliseconds between the beam's frames (five a second, the main loop's rate).
const BEAM_MS: u64 = 200;
/// Frames of the beam story: the lamp alone, the beam on the first ship, a second ship blocks
/// and the beam glides over, the first is answered, and the second sails.
pub(super) const BEAM_FRAMES: [i32; 5] = [2, 4, 8, 4, 8];

/// The beam lighting one blocked ship, gliding to a second that blocks, staying when the first
/// is answered, and following the second as it sails.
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
    let at = |dx: i32, dy: i32, rig: Rig, blocked: bool, key: u64| {
        let mut s = ship_at(
            &view,
            (lamp.0 + dx, lamp.1 + dy),
            look(rig, Sails::Half, blocked),
        );
        s.key = key;
        s
    };
    let [dark, first, glide, answered, _] = BEAM_FRAMES;
    let mut glide_state = None;
    (0..BEAM_FRAMES.iter().sum::<i32>())
        .map(|i| {
            let (ships, lit) = if i < dark {
                (vec![at(70, 112, Rig::Brig, false, 1)], None)
            } else if i < dark + first {
                (vec![at(70, 112, Rig::Brig, true, 1)], Some(0))
            } else if i < dark + first + glide {
                let ships = vec![
                    at(70, 112, Rig::Brig, true, 1),
                    at(165, 104, Rig::Ship, true, 2),
                ];
                (ships, Some(1))
            } else {
                let sail = (i - (dark + first + glide + answered)).max(0) * 6;
                let ships = vec![
                    at(70, 112, Rig::Brig, false, 1),
                    at(165 - sail, 104, Rig::Ship, true, 2),
                ];
                (ships, Some(1))
            };
            let mut canvas = base.clone();
            let boxes = paint_fleet(&mut canvas, &view, &ships, 0);
            let target = lit.map(|n| (ships[n].key, boxes[n].spot));
            let t_ms = u64::try_from(i).unwrap_or(0) * BEAM_MS;
            paint_lamp(&mut canvas, &view, lamp, true, ONE * i / 6);
            if let Some(end) = Glide::step(&mut glide_state, target, t_ms) {
                paint_spotlight(&mut canvas, &view, lamp, end);
            }
            crop(&canvas, (lamp.0 - 30, lamp.1 - 30), (260, 170))
        })
        .collect()
}

/// `SNOW_FRAMES` frames of normal snow, 200 ms apart, over a quiet ship.
fn snow() -> Vec<RgbFrame> {
    let view = View::new(2);
    let mut sea = night(&view);
    let ship = ship_at(&view, (200, 160), look(Rig::Brig, Sails::Furled, false));
    paint_fleet(&mut sea, &view, &[ship], 0);
    let mut snow = Snowfall::new(&view, Snow::Normal);
    (0..SNOW_FRAMES)
        .map(|i| {
            let mut canvas = sea.clone();
            snow.paint(&mut canvas, u64::try_from(i).unwrap_or(0) * 200);
            crop(&canvas, (100, 60), (200, 140))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{BEAM_FRAMES, BOB_FRAMES, SNOW_FRAMES, beam, motion, snow};
    use crate::world::fixed::ONE;
    use crate::world::fleet_draw::BOB_PERIOD;

    #[test]
    fn the_bob_cycle_is_its_period_at_eight_frames_a_second() {
        assert_eq!(BOB_FRAMES * ONE, BOB_PERIOD * 8);
    }

    #[test]
    fn the_bob_cycle_comes_back_to_where_it_began() {
        let frames = motion();
        assert_eq!(frames.len(), usize::try_from(BOB_FRAMES).unwrap_or(0));
        assert_ne!(frames[0], frames[frames.len() / 2]);
        let dark = |f: &super::RgbFrame| f.px.iter().filter(|p| p.b > 150).count();
        assert!(dark(&frames[0]).abs_diff(dark(&frames[1])) < 40);
    }

    /// The summed brightness of pixel `(x, y)` of `f`.
    fn lit(f: &super::RgbFrame, x: usize, y: usize) -> u32 {
        let p = f.px[y * usize::from(f.width) + x];
        u32::from(p.r) + u32::from(p.g) + u32::from(p.b)
    }

    #[test]
    fn the_beam_lights_a_ship_and_glides_to_the_next() {
        let frames = beam();
        assert_eq!(
            frames.len(),
            usize::try_from(BEAM_FRAMES.iter().sum::<i32>()).unwrap_or(0)
        );
        // The pool is on the first ship (crop x 99, y 135) before the second blocks, on the
        // second (x 190, y 128) after the glide, and gone from the first by then.
        assert!(lit(&frames[1], 99, 135) < lit(&frames[5], 99, 135));
        // It appears on the first ship the frame it is blocked, with no glide from the lamp.
        assert!(lit(&frames[1], 99, 135) + 30 < lit(&frames[2], 99, 135));
        assert!(lit(&frames[2], 99, 135) > lit(&frames[9], 99, 135));
        assert!(lit(&frames[13], 190, 128) > lit(&frames[5], 190, 128));
        assert!(lit(&frames[5], 99, 135) > lit(&frames[13], 99, 135));
    }

    #[test]
    fn the_beam_follows_the_second_ship_as_it_sails_left() {
        let frames = beam();
        // The pool's right rim leaves x 215 (crop) as the ship sails left.
        assert!(lit(&frames[17], 215, 128) > lit(&frames[25], 215, 128));
    }

    #[test]
    fn every_snow_frame_differs_from_the_one_before() {
        let frames = snow();
        assert_eq!(frames.len(), usize::try_from(SNOW_FRAMES).unwrap_or(0));
        assert!(frames.windows(2).count() > 0, "no frames to compare");
        assert_ne!(
            frames[0],
            frames[frames.len() - 1],
            "the snow ends as it began"
        );
        for (i, w) in frames.windows(2).enumerate() {
            assert_ne!(w[0], w[1], "frame {} holds still", i + 1);
        }
    }
}
