//! What rides with a ship's hull, as pictures to lay over the cells in place of painting it
//! (docs/decisions/0183): the hull with all that keeps still on it, and over that the cloth
//! of its flag, its flames and the glint on its ice, which move. Each is made by the
//! functions that paint the cells, cut out of its ground, and kept for as long as the ship
//! looks the same, so a ship that only sails, bobs or flies its flag sends no picture again.
//!
//! Must not know: sessions, files, cells, how a picture reaches the screen.

use std::sync::Arc;

use ccworld_term::{Picture, Rgb};

use super::super::crystal::{glint_at, paint_block, paint_glint};
use super::super::cutout::cutout;
use super::super::distress::{Blaze, fire_age, fire_step};
use super::super::extent::Rect;
use super::super::frost::paint_ice_collar;
use super::super::ship::flag;
use super::super::spotlight::paint_pool;
use super::built::Built;
use super::one::drawn_at;
use super::{Canvas, DrawnShip, Fx, ONE, Placed, ShipDraw, View, around, flag_pose};

#[cfg(test)]
mod tests;

/// The part of a ship that is its hull, with its sails, shadow and lights.
pub const HULL: u32 = 1 << 28;
/// The part that is the cloth of its signal flag.
pub const FLAG: u32 = 2 << 28;
/// The part that is its flames, sparks and smoke.
pub const FLAMES: u32 = 3 << 28;
/// The part that is the glint on its ice.
pub const GLINT: u32 = 4 << 28;

/// One picture of a ship and where it lies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// The ship's key and which part of it this is: `HULL`, `FLAG`, `FLAMES` or `GLINT`.
    pub key: (u64, u32),
    /// Where its top left pixel lies on the scene's picture.
    pub at: (i32, i32),
    /// Its pixels.
    pub picture: Arc<Picture>,
    /// Its height in the stack: a piece lies over every piece of a lower order. A ship's
    /// orders are the four from eight times its place in the fleet, the farthest ship's
    /// being 0, plus four.
    pub order: i32,
    /// The ship's waterline at rest: what lies farther down the picture is in front of it.
    pub foot: i32,
}

/// What a hull's picture shows besides its sprite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Riding {
    /// The view's scale.
    pub(super) k: i32,
    /// How frosted it is.
    pub(super) share: u16,
    /// How far up its crystal stands; 0 without one.
    pub(super) cold: u16,
    /// Whether the crystal's outline is the dark one, for a pale ground.
    pub(super) pale: bool,
    /// Whether it lies at anchor.
    pub(super) cable: bool,
    /// How far its fire has grown; `None` without one.
    pub(super) fire: Option<u64>,
    /// The corks of the net at its stern; `None` without one.
    pub(super) corks: Option<Rgb>,
}

/// A picture and where its top left lies from the point it is placed by.
type Held = (Arc<Picture>, (i32, i32));

/// The beam's pool on a hull is kept for this many places of the pool on it: a ship at rest
/// under the beam has three, one for each row of its bob.
const LIT: usize = 4;

/// The picture of a hull, kept with its sprite.
#[derive(Debug)]
pub(super) struct Body {
    /// What it was made for.
    riding: Riding,
    /// Its pixels.
    picture: Arc<Picture>,
    /// From the sprite's left column and waterline row to the picture's top left.
    off: (i32, i32),
    /// The picture with the beam's pool on it, by where the pool's middle lies on it; the
    /// one used last is last.
    lit: Vec<((i32, i32), Arc<Picture>)>,
}

impl Body {
    /// The picture with the beam's pool round `end`, a point on it, shining on it. What the
    /// picture covers is lit as the pool lights the cells; what it leaves clear stays clear.
    pub(super) fn lit(&mut self, view: &View, end: (i32, i32)) -> Arc<Picture> {
        if let Some(at) = self.lit.iter().position(|(e, _)| *e == end) {
            let kept = self.lit.remove(at);
            self.lit.push(kept);
        } else {
            if self.lit.len() >= LIT {
                self.lit.remove(0);
            }
            self.lit
                .push((end, Arc::new(lit(&self.picture, view, end))));
        }
        self.lit
            .last()
            .map_or_else(|| Arc::clone(&self.picture), |(_, p)| Arc::clone(p))
    }
}

/// `picture` with the beam's pool round `end` on its colours, and its own alpha.
fn lit(picture: &Picture, view: &View, end: (i32, i32)) -> Picture {
    let (w, h) = (i32::from(picture.width), i32::from(picture.height));
    let mut c = Canvas::new(w, h);
    let places = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
    for ((x, y), p) in places.zip(picture.rgba.as_chunks::<4>().0.iter()) {
        c.set(x, y, Rgb::new(p[0], p[1], p[2]));
    }
    paint_pool(&mut c, view, end);
    let rgba = c
        .pixels()
        .iter()
        .zip(picture.rgba.as_chunks::<4>().0.iter())
        .flat_map(|(p, old)| [p.r, p.g, p.b, old[3]])
        .collect();
    Picture {
        width: picture.width,
        height: picture.height,
        rgba,
    }
}

/// Makes `built` hold the picture of its hull as `riding` has it: made anew only when
/// `riding` is not what the picture it holds was made for.
pub(super) fn hold(built: &mut Built, view: &View, riding: Riding) {
    if built.body.as_ref().is_some_and(|b| b.riding == riding) {
        return;
    }
    let made = body(built, view, &riding);
    let old = built.body.take();
    built.body = made.map(|(picture, off)| match old {
        // The same pixels, as while a crystal grows by less than a row: the terminal has
        // them, so the picture it knows is kept.
        Some(old) if *old.picture == picture && old.off == off => Body { riding, ..old },
        _ => Body {
            riding,
            picture: Arc::new(picture),
            off,
            lit: Vec::new(),
        },
    });
}

/// The picture of the hull of `built` as `riding` has it, and where its top left lies from
/// the sprite's left column and waterline row: in the order the cells are painted, the
/// shadow and the reflection, the anchor cable, the sprite, its crystal, the staff of its
/// flag, the ice round it, the light of its fire, the net at its stern and the light of its
/// lanterns.
fn body(built: &Built, view: &View, riding: &Riding) -> Option<(Picture, (i32, i32))> {
    let sprite = built.sprite_at(riding.share);
    let (tw, th) = (sprite.width(), sprite.height());
    // Room for what stands out past the sprite: a crystal's points, the light of a lantern
    // or a fire, and below it the reflection.
    let pad = 16 * view.k.max(1);
    let wl = pad + th - 1;
    let placed = Placed {
        sprite,
        x: pad,
        wl,
        hx0: pad + built.hull.0,
        hx1: pad + built.hull.1,
        mirror: built.mirror,
    };
    let drawn = drawn_at(built, &placed, wl, view);
    let paint = |c: &mut Canvas| {
        around::shadow(c, view, &placed);
        around::reflection(c, view, &placed);
        if riding.cable {
            around::cable(c, view, &placed);
        }
        c.lay(built.layer_at(riding.share), (pad, pad));
        if let Some(ice) = built.crystal().filter(|_| riding.cold > 0) {
            paint_block(c, view, ice, (pad, pad), riding.cold, Some(riding.pale));
        }
        if built.look.flag.is_some() {
            let run = built.halyard;
            let put = &mut |x, y, colour| c.set(x, y, colour);
            flag::staff(put, pad + run.x, pad + run.top, pad + run.mast_top);
        }
        paint_ice_collar(c, view, &drawn, riding.share);
        if let Some(fire) = riding
            .fire
            .and_then(|age| Blaze::of(view, &drawn, 0, 0, (age, 0)))
        {
            fire.light(c, view);
        }
        around::scrap(c, view, &placed, riding.corks);
        around::glow(c, view, &placed, &built.lanterns);
    };
    let (picture, at) = cutout((tw + 2 * pad, th + 2 * pad), &paint)?;
    Some((picture, (at.0 - pad, at.1 - wl)))
}

/// Where the pictures of one ship go: the fleet's pieces, with the pictures ships share.
pub(super) struct Sink<'a> {
    /// The pieces of the frame so far, the farthest ship's first.
    pub(super) pieces: &'a mut Vec<Piece>,
    /// The pictures that are not a hull's.
    pub(super) stock: &'a mut Stock,
    /// The ship's place in the fleet, the farthest being 0.
    pub(super) rank: i32,
}

/// Hands out the pictures of the ship `draw`, whose hull's picture `built` holds, placed at
/// `at.0` and drawn at `at.1`, at scene time `now.0` with its flag `now.1` of the way up.
pub(super) fn ride(
    sink: &mut Sink,
    view: &View,
    draw: &ShipDraw,
    built: &Built,
    at: (&Placed, &DrawnShip),
    now: (Fx, Fx),
) {
    let ((placed, drawn), (time, raised)) = (at, now);
    let Some(body) = &built.body else {
        return;
    };
    let (rank, foot) = (sink.rank, drawn.waterline);
    let pieces = &mut *sink.pieces;
    let mut put = |part: u32, picture: &Arc<Picture>, at: (i32, i32)| {
        pieces.push(Piece {
            key: (draw.key, part),
            at,
            picture: Arc::clone(picture),
            order: 8 * rank + 3 + i32::try_from(part >> 28).unwrap_or(0),
            foot,
        });
    };
    let from = |held: &Held, x: i32, y: i32| (x + held.1.0, y + held.1.1);
    put(
        HULL,
        &body.picture,
        (placed.x + body.off.0, placed.wl + body.off.1),
    );
    if let Some(colour) = built.look.flag {
        let run = built.halyard;
        let row = run.deck + (run.top - run.deck) * raised / ONE;
        let dir = if placed.mirror { -1 } else { 1 };
        let cloth = (built.len, colour, dir, flag_pose(time, draw.key));
        if let Some(held) = sink.stock.cloth(cloth) {
            put(
                FLAG,
                &held.0,
                from(&held, placed.x + run.x, placed.top() + row),
            );
        }
    }
    if let Some(age) = draw.fx.error_ms.and_then(fire_age) {
        let size = (placed.sprite.width(), placed.sprite.height());
        if let Some(held) = sink.stock.flames(view, draw.key, size, (age, time)) {
            put(FLAMES, &held.0, from(&held, placed.x, placed.wl));
        }
    }
    let ice = built.crystal().filter(|_| body.riding.cold > 0);
    let tip = ice.and_then(|ice| {
        let at = (placed.x, placed.top());
        glint_at(ice, at, body.riding.cold, (draw.key, time))
    });
    if let (Some(tip), Some(held)) = (tip, sink.stock.star()) {
        put(GLINT, &held.0, from(&held, tip.0, tip.1));
    }
}

/// A cloth: the hull's length, its colour, the side it flies to and the pose of its fold.
type Cloth = (i32, Rgb, i32, i32);

/// The flames of one burning ship: a picture for each step of a fire's round, as they come.
#[derive(Debug)]
struct Flames {
    /// The ship's key.
    key: u64,
    /// What they were made for: the fire's growth, the sprite's size and the view's scale.
    of: (u64, (i32, i32), i32),
    /// The pictures made so far, by step.
    steps: Vec<(usize, Option<Held>)>,
    /// The frame they were last asked for in.
    frame: u64,
}

/// The pictures that are not a hull's: every cloth shown so far, the flames of the ships
/// that burn, and the glint. A cloth is a few pixels and there is one for each colour, pose,
/// side and length, so they are kept; flames go with their fire.
#[derive(Debug, Default)]
pub(super) struct Stock {
    /// The cloths.
    cloths: Vec<(Cloth, Option<Held>)>,
    /// The flames, by ship.
    fires: Vec<Flames>,
    /// The glint.
    star: Option<Held>,
    /// Counts the frames.
    frame: u64,
}

impl Stock {
    /// Starts a frame.
    pub(super) fn begin(&mut self) {
        self.frame += 1;
    }

    /// Ends a frame: the flames of a ship that did not burn in it are dropped.
    pub(super) fn end(&mut self) {
        let frame = self.frame;
        self.fires.retain(|f| f.frame == frame);
    }

    /// The picture of `cloth`, placed by the point [`flag::cloth`] is given.
    fn cloth(&mut self, cloth: Cloth) -> Option<Held> {
        if let Some((_, held)) = self.cloths.iter().find(|(c, _)| *c == cloth) {
            return held.clone();
        }
        let (len, colour, dir, pose) = cloth;
        let (wide, high) = flag::size(len);
        // The cloth lies on either side of its point, and its fold moves it a pixel.
        let at = (wide + 1, 2);
        let paint = |c: &mut Canvas| {
            let put = &mut |x, y, colour| c.set(x, y, colour);
            flag::cloth(put, at, dir, len, colour, pose);
        };
        let held = cutout((2 * wide + 3, high + 4), &paint)
            .map(|(picture, top)| (Arc::new(picture), (top.0 - at.0, top.1 - at.1)));
        self.cloths.push((cloth, held.clone()));
        held
    }

    /// The picture of the flames, sparks and smoke of the ship `key`, whose sprite is `size`
    /// pixels, `at.0` milliseconds into its fire at scene time `at.1`: placed by the
    /// sprite's left column and its waterline row.
    fn flames(&mut self, view: &View, key: u64, size: (i32, i32), at: (u64, Fx)) -> Option<Held> {
        let (age, time) = at;
        let of = (age, size, view.k);
        let frame = self.frame;
        if !self.fires.iter().any(|f| f.key == key) {
            self.fires.push(Flames {
                key,
                of,
                steps: Vec::new(),
                frame,
            });
        }
        let fire = self.fires.iter_mut().find(|f| f.key == key)?;
        if fire.of != of {
            (fire.of, fire.steps) = (of, Vec::new());
        }
        fire.frame = frame;
        let step = fire_step(time);
        if let Some((_, held)) = fire.steps.iter().find(|(s, _)| *s == step) {
            return held.clone();
        }
        let held = flames(view, key, size, at);
        fire.steps.push((step, held.clone()));
        held
    }

    /// The picture of a glint, placed by its middle.
    fn star(&mut self) -> Option<Held> {
        if self.star.is_none() {
            self.star = cutout((3, 3), &|c| paint_glint(c, (1, 1)))
                .map(|(picture, top)| (Arc::new(picture), (top.0 - 1, top.1 - 1)));
        }
        self.star.clone()
    }
}

/// The flames of the ship `key` as [`Stock::flames`] gives them, made.
fn flames(view: &View, key: u64, (tw, th): (i32, i32), at: (u64, Fx)) -> Option<Held> {
    // Smoke rises 16 pixels a scale over a flame's tip and drifts 6 to the side.
    let pad = 24 * view.k.max(1);
    let wl = pad + th - 1;
    let hull = Rect {
        x0: pad,
        y0: pad,
        x1: pad + tw - 1,
        y1: wl,
    };
    let drawn = DrawnShip {
        x0: pad,
        top: pad,
        x1: pad + tw - 1,
        waterline: wl,
        spot: (pad, wl),
        body: hull,
        bare: hull,
    };
    let fire = Blaze::of(view, &drawn, 0, key, at)?;
    let (picture, top) = cutout((tw + 2 * pad, th + 2 * pad), &|c| fire.flames(c, view))?;
    Some((Arc::new(picture), (top.0 - pad, top.1 - wl)))
}
