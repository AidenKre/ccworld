//! `Scene`: caches the static layer per size and repaints each moving layer at its own rate.
//! Land, snow, skerries, harbour and things are painted once; the sea and aurora once every
//! `SEA_STEP_S` seconds; ships, spotlight, lamp and snowfall on every frame. The sea ice is
//! rebuilt only when the share it shows changes, which a thaw does in ten steps, and the fish
//! rack changes only when a bar's length does.
//!
//! Must not know: sessions, files, cells.

mod base;
#[cfg(test)]
mod cold;
mod snow;
#[cfg(test)]
mod snow_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod track_tests;

use ccworld_term::Rgb;

use self::base::Base;
use super::backdrop::{paint_floes, paint_rocks, paint_sky_and_sea};
use super::canvas::{Backing, Canvas, Packed};
use super::dory::{Afloat, Water};
use super::fixed::{floor, fx, secs};
use super::fleet_draw::{DrawnShip, Piece, ShipDraw, SpriteCache, paint_fleet_cached};
use super::geo::{LandMask, View};
use super::ice::{ICE_FULL, THAW_MS, THAW_STEP_MS, thaw_layer};
use super::layer::Layer;
use super::mark::{Mark, Marks, Part};
use super::shore::{paint_harbour, paint_snow};
use super::snowfall::{Snow, Snowfall};
use super::spotlight::{Glide, paint_spotlight};
use super::things::racks::{Catch, Rack};
use super::things::{paint_lamp, paint_things};
use super::wharfman::{Print, paint_prints};

pub use super::backdrop::SEA_STEP_S;

/// The second the sea step of `t_ms` starts at.
fn sea_step(t_ms: u64) -> u64 {
    let whole = u64::try_from(floor(secs(t_ms))).unwrap_or(0);
    whole - whole % SEA_STEP_S
}

/// How many of the floes a thaw has not yet melted at step `n`, out of 256.
fn thaw_kept(n: u64) -> u16 {
    u16::try_from(256 * THAW_STEPS.saturating_sub(n) / THAW_STEPS).unwrap_or(0)
}

/// `canvas` as runs.
fn packed(canvas: &Canvas) -> Packed {
    let mut packed = Packed::default();
    packed.pack(canvas);
    packed
}

/// Steps of a thaw.
const THAW_STEPS: u64 = THAW_MS / THAW_STEP_MS;
/// The smallest fall in the share that thaws instead of snapping: 10 points.
const THAW_DROP: u16 = 100;

/// Paints every layer that never moves: the land and its snow, the skerries and the drifting
/// ice, the harbour works and the things standing on the land. Returns the lighthouse lamp, in
/// screen pixels.
pub fn paint_statics(c: &mut Canvas, view: &View, mask: &LandMask) -> (i32, i32) {
    paint_fixed(c, view, mask, true)
}

/// Paints the layers of [`paint_statics`] that stand out of the water, the same way: all but
/// the drifting ice, which lies flat on it.
pub fn paint_solid_statics(c: &mut Canvas, view: &View, mask: &LandMask) {
    paint_fixed(c, view, mask, false);
}

/// [`paint_statics`], with the drifting ice only when `floes`.
fn paint_fixed(c: &mut Canvas, view: &View, mask: &LandMask, floes: bool) -> (i32, i32) {
    paint_snow(c, view, mask);
    paint_rocks(c, view, mask);
    if floes {
        paint_floes(c, view, mask);
    }
    paint_harbour(c, view, mask);
    paint_things(c, view, mask)
}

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
    /// Where a dory may lie: of this view, so it goes when the scene does.
    water: Water,
    /// Every pixel the land, harbour and things cover; the rest shows the sea.
    statics: Layer,
    /// The sea ice of `ice_key`; empty when there is none.
    ice: Layer,
    /// What `ice` was built for: the share shown, the share a thaw began at (the share shown
    /// outside a thaw) and the thaw's step.
    ice_key: (u16, u16, u64),
    /// The thaw under way, if any: the share shown when it began, the share it thaws to, and
    /// when it began.
    thaw: Option<(u16, u16, u64)>,
    /// The fish rack, which `statics` does not hold.
    rack: Rack,
    /// How many times `ice` was built.
    ice_builds: u64,
    /// Sky, sea and aurora of `sea_second`, packed: it is read only at a sea step, and takes
    /// a sixth of the memory it has as pixels.
    sea: Packed,
    /// `sea` with the ice and then the statics over it.
    base: Base,
    /// The second of the clock `sea` was painted for, the start of a sea step; `None` before
    /// the first frame.
    sea_second: Option<u64>,
    /// The step whose sea is in `base`; `sea` may already hold the next one's.
    base_second: Option<u64>,
    /// How long before a step its sea may be painted; 0 paints it when the step turns.
    sea_lead_ms: u64,
    /// The frame handed out by `paint`. It is also where the sea is painted, so that no third
    /// picture of the window's size is held or allocated again and again.
    frame: Canvas,
    /// The ship sprites of the last frame: rebuilding them was most of a frame's cost.
    sprites: SpriteCache,
    /// The spotlight's glide between ships.
    glide: Option<Glide>,
    /// Where the beam's end was drawn in the last frame; `None` if there was no beam.
    beam: Option<(i32, i32)>,
    /// Which snow falls.
    snow: Snow,
    /// The drifting snow, built for the first frame that has it.
    drifting: Option<Snowfall>,
    /// The footprints in the snow of the land.
    prints: Vec<Print>,
    /// The pixels the drifting snow on `frame` blended, with what they held before.
    flaked: Vec<(i32, i32, Rgb)>,
    /// Whether a build must write the sea into the frame even when the frame holds it: the
    /// reference the tests compare the shortcut with.
    #[cfg(test)]
    always_unpack: bool,
    /// How many builds took the shortcut.
    #[cfg(test)]
    unpacks_skipped: u64,
}

/// Pixels (30,000 cells) from which the frame's canvas notes its writes: below this the
/// marking of every written pixel costs more than the cells it saves the encoder (measured:
/// 136x40 +8% of a frame, 272x80 even, 408x120 -8%).
const TRACK_PIXELS: i64 = 240_000;

/// Whether the frame of a scene of `view` is large enough to track.
fn tracks(view: &View) -> bool {
    i64::from(view.w) * i64::from(view.h) >= TRACK_PIXELS
}

impl Scene {
    /// The scene at pixel multiplier `k` (clamped to 1..=2), with its static layer painted.
    pub fn new(k: i32) -> Scene {
        Scene::for_view(View::new(k))
    }

    /// The scene of `view`, with its static layer painted.
    pub fn for_view(view: View) -> Scene {
        let mask = LandMask::new(&view);
        let mut sea = Canvas::new(view.w, view.h);
        paint_sky_and_sea(&mut sea, &view, 0);
        let mut all = sea.clone();
        let lamp = paint_statics(&mut all, &view, &mask);
        let covered = all.pixels().iter().zip(sea.pixels());
        let statics = Layer::from_pixels(covered.map(|(&p, &s)| (p != s).then_some(p)), view.w);
        let held = packed(&sea);
        // The two grounds the water is read from are painted on the two pictures there are,
        // so the build holds no third.
        let mut frame = all;
        let water = Water::painted(&view, &mask, &mut frame, &mut sea);
        held.unpack_into(&mut frame);
        // A frame that tracks takes back few blocks of its base, so reading them from runs
        // costs little; any other takes all of it on every paint.
        let base = if tracks(&view) {
            frame.track();
            Base::Runs(Backing::default())
        } else {
            Base::Pixels(sea)
        };
        Scene {
            view,
            lamp,
            mask,
            water,
            statics,
            ice: Layer::default(),
            ice_key: (0, 0, 0),
            thaw: None,
            rack: Rack::new(&view),
            ice_builds: 0,
            base,
            frame,
            sea: held,
            sea_second: None,
            base_second: None,
            sea_lead_ms: 0,
            sprites: SpriteCache::default(),
            glide: None,
            beam: None,
            snow: Snow::default(),
            drifting: None,
            prints: Vec::new(),
            flaked: Vec::new(),
            #[cfg(test)]
            always_unpack: false,
            #[cfg(test)]
            unpacks_skipped: 0,
        }
    }

    /// Which snow falls from the next `paint` on.
    pub fn set_snow(&mut self, snow: Snow) {
        if snow != self.snow {
            self.snow = snow;
            self.drifting = None;
        }
    }

    /// Has the fish rack show `catch` from the next `paint` on.
    pub fn set_catch(&mut self, catch: &Catch) {
        self.rack.show(catch);
    }

    /// Has the snow of the land show exactly `prints` from the next `paint` on.
    pub fn set_prints(&mut self, prints: &[Print]) {
        self.prints.clear();
        self.prints.extend_from_slice(prints);
    }

    /// The picture of the fish rack in the last `paint`; `None` while it is in the frame.
    pub fn rack(&self) -> Option<&Piece> {
        self.rack.piece()
    }

    /// From now on a paint within `lead_ms` of the next sea step repaints that step's sea
    /// early, so that the frame which turns the step does not pay for it too. No frame
    /// changes. With a `lead_ms` of more than the time between paints, one falls inside.
    pub fn paint_sea_ahead(&mut self, lead_ms: u64) {
        self.sea_lead_ms = lead_ms;
    }

    /// Repaints the sea layer for the step starting at `second` unless it holds that one;
    /// returns whether it did.
    fn hold_sea(&mut self, second: u64) -> bool {
        if self.sea_second == Some(second) {
            return false;
        }
        let at = fx(i32::try_from(second).unwrap_or(0));
        // On the frame's pixels, which the frame copies from the base again at once: a scratch,
        // so that the encoder is not told that the whole frame changed.
        let (sea, view) = (&self.sea, &self.view);
        self.frame.scratch(|frame| {
            // Every row down to the last sea row is painted from its first pixel to its last;
            // what lies below is only ever added to, so it is taken from the last sea.
            sea.unpack_rows_from(frame, view.bottom.saturating_add(1));
            paint_sky_and_sea(frame, view, at);
        });
        self.sea.pack(&self.frame);
        self.sea_second = Some(second);
        true
    }

    /// Builds the base from the sea, the ice, the statics and the rack; `holds_sea` as for [`Base::build`].
    fn build_base(&mut self, holds_sea: bool) {
        #[cfg(test)]
        let holds_sea = {
            let holds_sea = holds_sea && !self.always_unpack;
            assert!(!holds_sea || self.frame == self.sea.to_canvas());
            self.unpacks_skipped += u64::from(holds_sea);
            holds_sea
        };
        let over = ([&self.ice, &self.statics], &self.rack);
        self.base.build(&self.sea, over, &mut self.frame, holds_sea);
    }

    /// The camera of this scene.
    pub fn view(&self) -> &View {
        &self.view
    }

    /// Where the dories of this scene may lie.
    pub fn water(&self) -> &Water {
        &self.water
    }

    /// The dories on the water in the last `paint`. They are not painted into its picture:
    /// whoever shows the frame draws them over it (docs/decisions/0180).
    pub fn dories(&self) -> &[Afloat] {
        &self.sprites.afloat
    }

    /// Leaves the ships and the fish rack out of the picture from the next `paint` on and
    /// hands them out as [`Scene::pieces`] and [`Scene::rack`], for a terminal that lays pictures over its cells; or paints them
    /// again (docs/decisions/0183). What lies on the water, a wake or a fire's glow, is
    /// painted either way.
    pub fn set_pictures(&mut self, on: bool) {
        self.sprites.picture(on);
        self.rack.set_pictures(on);
    }

    /// The pictures of the ships in the last `paint`, the farthest ship's first; none while
    /// the ships are painted. The beam's pool lights the picture of the ship it rests on;
    /// its shaft, the alarm's shafts and the snow pass behind the pictures.
    pub fn pieces(&self) -> &[Piece] {
        self.sprites.pieces()
    }

    /// The lighthouse lamp, in screen pixels: where the spotlight starts.
    pub fn lamp(&self) -> (i32, i32) {
        self.lamp
    }

    /// Where the spotlight's pool was centred in the last `paint`; `None` if it was dark.
    #[cfg(test)]
    pub(crate) fn beam_end(&self) -> Option<(i32, i32)> {
        self.beam
    }

    /// The sky, sea and aurora of the sea step of the last `paint`, or of the next one after
    /// a paint made ahead (see [`Scene::paint_sea_ahead`]).
    pub fn sea_layer(&self) -> Canvas {
        self.sea.to_canvas()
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
        let kept = thaw_kept(n);
        self.ice = if from == 0 {
            Layer::default()
        } else {
            let pixels = thaw_layer(&self.view, &self.mask, shown, from, kept);
            Layer::from_pixels(pixels, self.view.w)
        };
        true
    }

    /// The canvas the last `paint` drew.
    pub fn frame(&self) -> &Canvas {
        &self.frame
    }

    /// Whether this scene is large enough to take back only the blocks written.
    pub(crate) fn takes_blocks_back(&self) -> bool {
        tracks(&self.view)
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
        self.paint_marked(input, &mut Marks::default())
    }

    /// [`Scene::paint`], leaving a mark in `marks` after each of its parts, from
    /// [`Part::Sea`] to [`Part::Snow`].
    pub fn paint_marked(
        &mut self,
        input: &SceneInput,
        marks: &mut Marks,
    ) -> (&mut Canvas, Vec<DrawnShip>) {
        self.paint_marked_at(input, input.t_ms, marks)
    }

    /// [`Scene::paint_marked`] with the drifting snow at `snow_ms` while all else is at
    /// `input.t_ms`: the picture a snow frame must equal (docs/decisions/0123).
    pub fn paint_marked_at(
        &mut self,
        input: &SceneInput,
        snow_ms: u64,
        marks: &mut Marks,
    ) -> (&mut Canvas, Vec<DrawnShip>) {
        self.undo_flakes();
        let t = secs(input.t_ms);
        let second = sea_step(input.t_ms);
        let turned = self.base_second != Some(second);
        let ahead = sea_step(input.t_ms.saturating_add(self.sea_lead_ms));
        let painted = if turned {
            self.hold_sea(second)
        } else {
            ahead != second && self.hold_sea(ahead)
        };
        marks.mark(Mark::of(painted, Part::Sea));
        let iced = self.step_ice(input.ice, input.t_ms);
        let hung = self.rack.take_changed();
        if turned || iced || hung {
            // New ice or rack on a frame that painted ahead: this step's sea has to come back. A
            // sea just painted was packed from the frame, which nothing has written on
            // since, so the frame holds it exactly.
            let holds_sea = (turned && painted) || self.hold_sea(second);
            self.build_base(holds_sea);
            self.base_second = Some(second);
        }
        marks.mark(Mark::of(turned || iced || hung, Part::Base));
        let frame = &mut self.frame;
        self.base.put_into(frame);
        paint_prints(frame, &self.prints);
        marks.mark(Mark::Ran(Part::Copy));
        let drawn = paint_fleet_cached(
            frame,
            &self.view,
            &self.water,
            input.ships,
            t,
            &mut self.sprites,
        );
        marks.mark(Mark::Ran(Part::Fleet));
        let target = input
            .spotlight
            .and_then(|i| Some((input.ships.get(i)?.key, drawn.get(i)?.spot)));
        self.beam = Glide::step(&mut self.glide, target, input.t_ms);
        if let Some(end) = self.beam {
            paint_spotlight(frame, &self.view, self.lamp, end);
            // A pool still gliding would need the ship's picture made anew at every step.
            if let Some((key, _)) = target.filter(|(_, spot)| *spot == end) {
                self.sprites.light(&self.view, end, key);
            }
        }
        paint_lamp(frame, &self.view, self.lamp, input.alarm, t);
        marks.mark(Mark::Ran(Part::Light));
        self.paint_flakes(snow_ms);
        marks.mark(Mark::Ran(Part::Snow));
        (&mut self.frame, drawn)
    }
}
