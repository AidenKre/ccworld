//! `Scene`: caches the static layer per size and repaints each moving layer at its own rate.
//! Land, snow, skerries, harbour and things are painted once; the sea and aurora once every
//! `SEA_STEP_S` seconds; ships, spotlight, lamp and snowfall on every frame. The sea ice is
//! rebuilt only when the share it shows changes, which a thaw does in ten steps.
//!
//! Must not know: sessions, files, cells.

#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

use super::backdrop::{paint_skerries, paint_sky_and_sea};
use super::canvas::Canvas;
use super::fixed::{Fx, floor, fx};
use super::fleet_draw::{DrawnShip, ShipDraw, SpriteCache, paint_fleet_cached};
use super::geo::{LandMask, View};
use super::ice::{ICE_FULL, THAW_MS, THAW_STEP_MS, thaw_layer};
use super::shore::{paint_harbour, paint_snow};
use super::spotlight::{Glide, paint_spotlight};
use super::things::{paint_lamp, paint_things};
use super::weather::paint_snowfall;

/// The animation clock's period in seconds, about 15 hours: a whole number of every cycle,
/// so the wrap is an ordinary step. `sin` repeats every 1608 (`TAU`), so the aurora's and
/// glints' phases (`t / 16`, 38 t, 12 t, 9 t over whole seconds) repeat after 1608 s, the
/// ship bob (538 t) after 804 s and the alarm beam after 8 s; the swell moves one of the
/// 272 pixels at k = 1 every 3 s. 54672 = 34 * 1608 = 67 * 816. Only the snowfall jumps,
/// and a snow step moves every flake anyway.
const PERIOD_S: u64 = 54_672;

/// Seconds the sky, sea and aurora hold between repaints, starting from 0; it divides the
/// clock's period. A repaint changes about half the cells of the picture, so at one a second
/// it alone took ambient churn past 10%.
pub const SEA_STEP_S: u64 = 4;

/// Steps of a thaw.
const THAW_STEPS: u64 = THAW_MS / THAW_STEP_MS;
/// The smallest fall in the share that thaws instead of snapping: 10 points.
const THAW_DROP: u16 = 100;

/// What changes from one frame to the next.
#[derive(Clone, Copy, Debug)]
pub struct SceneInput<'a> {
    /// Milliseconds since the animation began; any value is valid.
    pub t_ms: u64,
    /// The ships to draw.
    pub ships: &'a [ShipDraw],
    /// The index into `ships` of the ship the spotlight is on; an index past the end draws
    /// no spotlight.
    pub spotlight: Option<usize>,
    /// The plan limit is hit: the lamp turns red and throws turning shafts.
    pub alarm: bool,
    /// How far the sea ice has closed in, from 0 to `ICE_FULL`; more is taken as full.
    pub ice: u16,
}

/// The harbour picture of one size, with the layers that do not change every frame kept
/// between frames.
#[derive(Debug)]
pub struct Scene {
    /// The camera.
    view: View,
    /// The lighthouse lamp, in screen pixels.
    lamp: (i32, i32),
    /// Which pixels are land, for the ice.
    mask: LandMask,
    /// Every pixel the land, harbour and things cover, row-major; `None` shows the sea.
    statics: Vec<Option<Rgb>>,
    /// The sea ice of `ice_key`, row-major; empty when there is none.
    ice: Vec<Option<Rgb>>,
    /// What `ice` was built for: the share shown, the share a thaw began at (the share shown
    /// outside a thaw) and the thaw's step.
    ice_key: (u16, u16, u64),
    /// The thaw under way, if any: the share shown when it began, the share it thaws to, and
    /// when it began.
    thaw: Option<(u16, u16, u64)>,
    /// How many times `ice` was built.
    ice_builds: u64,
    /// Sky, sea and aurora of `sea_second`.
    sea: Canvas,
    /// `sea` with the ice and then the statics over it.
    base: Canvas,
    /// The second of the clock `sea` was painted for, the start of a sea step; `None` before
    /// the first frame.
    sea_second: Option<u64>,
    /// The frame handed out by `paint`.
    frame: Canvas,
    /// The ship sprites of the last frame: rebuilding them was most of a frame's cost.
    sprites: SpriteCache,
    /// The spotlight's glide between ships.
    glide: Option<Glide>,
    /// Where the beam's end was drawn in the last frame; `None` if there was no beam.
    beam: Option<(i32, i32)>,
}

impl Scene {
    /// The scene at pixel multiplier `k` (clamped to 1..=2), with its static layer painted.
    pub fn new(k: i32) -> Scene {
        let view = View::new(k);
        let mask = LandMask::new(&view);
        let mut sea = Canvas::new(view.w, view.h);
        paint_sky_and_sea(&mut sea, &view, 0);
        let mut all = sea.clone();
        paint_snow(&mut all, &view, &mask);
        paint_skerries(&mut all, &view, &mask);
        paint_harbour(&mut all, &view, &mask);
        let lamp = paint_things(&mut all, &view, &mask);
        let statics = all
            .pixels()
            .iter()
            .zip(sea.pixels())
            .map(|(&p, &s)| (p != s).then_some(p))
            .collect();
        Scene {
            view,
            lamp,
            mask,
            statics,
            ice: Vec::new(),
            ice_key: (0, 0, 0),
            thaw: None,
            ice_builds: 0,
            base: sea.clone(),
            frame: sea.clone(),
            sea,
            sea_second: None,
            sprites: SpriteCache::default(),
            glide: None,
            beam: None,
        }
    }

    /// The camera of this scene.
    pub fn view(&self) -> &View {
        &self.view
    }

    /// The lighthouse lamp, in screen pixels: where the spotlight starts.
    pub fn lamp(&self) -> (i32, i32) {
        self.lamp
    }

    /// Where the spotlight's pool was centred in the last `paint`; `None` if it was dark.
    pub fn beam_end(&self) -> Option<(i32, i32)> {
        self.beam
    }

    /// The sky, sea and aurora of the sea step of the last `paint`.
    pub fn sea_layer(&self) -> &Canvas {
        &self.sea
    }

    /// The share of sea ice drawn in the last `paint`: the input's, or on its way down to it
    /// during a thaw.
    pub fn ice_shown(&self) -> u16 {
        self.ice_key.0
    }

    /// How many times the ice layer has been built: once per share shown, so a steady share
    /// costs one build and a thaw ten.
    pub fn ice_builds(&self) -> u64 {
        self.ice_builds
    }

    /// Moves the ice shown towards `target` at `t_ms` and rebuilds the layer if what it shows
    /// changed; returns whether it did. A fall of `THAW_DROP` or more thaws over `THAW_MS`;
    /// any other change snaps. A new target during a thaw ends that thaw: a target still
    /// `THAW_DROP` or more below the share shown starts a new thaw from there, any other snaps.
    fn step_ice(&mut self, target: u16, t_ms: u64) -> bool {
        let target = target.min(ICE_FULL);
        let shown = self.ice_key.0;
        if self.thaw.is_some_and(|(_, to, _)| to != target) {
            self.thaw = None;
        }
        if self.thaw.is_none() && shown >= target.saturating_add(THAW_DROP) {
            self.thaw = Some((shown, target, t_ms));
        }
        let key = match self.thaw {
            Some((from, to, start)) if t_ms.saturating_sub(start) < THAW_MS => {
                let n = t_ms.saturating_sub(start) / THAW_STEP_MS;
                let fall = u64::from(from - to) * n / THAW_STEPS;
                (from - u16::try_from(fall).unwrap_or(0), from, n)
            }
            _ => {
                self.thaw = None;
                (target, target, 0)
            }
        };
        if key == self.ice_key {
            return false;
        }
        self.ice_key = key;
        self.ice_builds += 1;
        let (shown, from, n) = key;
        let kept = u16::try_from(256 * (THAW_STEPS - n) / THAW_STEPS).unwrap_or(0);
        self.ice = if from == 0 {
            Vec::new()
        } else {
            thaw_layer(&self.view, &self.mask, shown, from, kept)
        };
        true
    }

    /// The canvas the last `paint` drew, to draw on after reading the scene's state: a canvas
    /// returned by `paint` keeps the scene borrowed.
    pub fn frame_mut(&mut self) -> &mut Canvas {
        &mut self.frame
    }

    /// Paints the frame at `input.t_ms` and returns it, with the ships' boxes in input
    /// order. The canvas is the scene's own and is painted over on the next call, so a
    /// caller may draw on it.
    pub fn paint(&mut self, input: &SceneInput) -> (&mut Canvas, Vec<DrawnShip>) {
        let t = clock(input.t_ms);
        let whole = u64::try_from(floor(t)).unwrap_or(0);
        let second = whole - whole % SEA_STEP_S;
        let iced = self.step_ice(input.ice, input.t_ms);
        let sea_moved = self.sea_second != Some(second);
        if sea_moved {
            let at = fx(i32::try_from(second).unwrap_or(0));
            paint_sky_and_sea(&mut self.sea, &self.view, at);
            self.sea_second = Some(second);
        }
        if sea_moved || iced {
            self.base.copy_from(&self.sea);
            self.base.paste(&self.ice, self.view.w, (0, 0));
            self.base.paste(&self.statics, self.view.w, (0, 0));
        }
        let frame = &mut self.frame;
        frame.copy_from(&self.base);
        let drawn = paint_fleet_cached(frame, &self.view, input.ships, t, &mut self.sprites);
        let target = input
            .spotlight
            .and_then(|i| Some((input.ships.get(i)?.key, drawn.get(i)?.spot)));
        self.beam = Glide::step(&mut self.glide, target, input.t_ms);
        if let Some(end) = self.beam {
            paint_spotlight(frame, &self.view, self.lamp, end);
        }
        paint_lamp(frame, &self.view, self.lamp, input.alarm, t);
        paint_snowfall(frame, &self.view, t);
        (frame, drawn)
    }
}

/// The animation time of `t_ms`, in 1/256 s, wrapped every `PERIOD_S`.
fn clock(t_ms: u64) -> Fx {
    Fx::try_from(t_ms % (PERIOD_S * 1000) * 256 / 1000).unwrap_or(0)
}
