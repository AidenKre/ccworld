//! `Scene`: caches the static layer per size and repaints each moving layer at its own rate.
//! Land, snow, skerries, harbour and things are painted once; the sea and aurora once every
//! `SEA_STEP_S` seconds; ships, spotlight, lamp and snowfall on every frame.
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
}

/// The harbour picture of one size, with the layers that do not change every frame kept
/// between frames.
#[derive(Debug)]
pub struct Scene {
    /// The camera.
    view: View,
    /// The lighthouse lamp, in screen pixels.
    lamp: (i32, i32),
    /// Every pixel the land, harbour and things cover, row-major; `None` shows the sea.
    statics: Vec<Option<Rgb>>,
    /// Sky, sea and aurora of `sea_second`.
    sea: Canvas,
    /// `sea` with the statics over it.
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
            statics,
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

    /// Paints the frame at `input.t_ms` and returns it, with the ships' boxes in input
    /// order. The canvas is the scene's own and is painted over on the next call, so a
    /// caller may draw on it.
    pub fn paint(&mut self, input: &SceneInput) -> (&mut Canvas, Vec<DrawnShip>) {
        let t = clock(input.t_ms);
        let whole = u64::try_from(floor(t)).unwrap_or(0);
        let second = whole - whole % SEA_STEP_S;
        if self.sea_second != Some(second) {
            let at = fx(i32::try_from(second).unwrap_or(0));
            paint_sky_and_sea(&mut self.sea, &self.view, at);
            self.base.copy_from(&self.sea);
            self.base.paste(&self.statics, self.view.w, (0, 0));
            self.sea_second = Some(second);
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
