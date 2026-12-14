//! Places and draws every ship on the sea: shadow, reflection, wake, anchor cable, lantern
//! glow and a gentle bob. Returns each ship's box in screen pixels for labels and selection.
//!
//! Must not know: sessions, files, cells.

mod around;
#[cfg(test)]
mod body_tests;
#[cfg(test)]
mod cache_tests;
#[cfg(test)]
mod frost_cache_tests;
#[cfg(test)]
mod hoist_tests;
#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

use super::canvas::Canvas;
use super::catch::paint_catch;
use super::crystal::{Shape, paint_crystal};
use super::distress::{paint_fire, paint_flare};
use super::dory::{Water, all_aboard, paint_dories};
use super::effects::ShipFx;
use super::extent::Rect;
use super::fixed::{Fx, ONE, TAU, fx, mul, round, sin};
use super::frost::{frost_share, frost_sprite, paint_ice_collar};
use super::geo::View;
use super::ship::{Halyard, ShipLook, ShipSprite, flag, hull_len, ship_sprite_unflagged};
use super::sprite::Sprite;
use super::sweep::swept_look;

/// How long a signal flag takes to run up its halyard when a ship first shows it.
pub const HOIST_MS: i64 = 1_400;
/// The fold in a flag's cloth moves on one pose this often; the four poses make 2.4 s, which
/// divides the scene clock's wrap.
pub const RIPPLE_MS: i64 = 600;

/// How fast the hull's bob turns: radians per second, in 1/256, so a turn takes `BOB_PERIOD`.
pub const BOB_RATE: Fx = 402;
/// One bob cycle in 1/256 s: 4 s, which divides the scene clock's wrap.
pub const BOB_PERIOD: Fx = TAU * ONE / BOB_RATE;

/// How many rows a hull stands off its rest line at scene time `time`, for a bob that turns at
/// `rate`, on a view of scale `k`, for a ship whose bob starts at `phase`.
pub fn bob_row(rate: Fx, k: i32, phase: i32, time: Fx) -> i32 {
    round(mul(179 * k, sin(mul(time, rate) + phase)))
}

/// Shadow under the hull.
const SHADOW: Rgb = Rgb::new(2, 6, 16);
/// Wake foam.
const FOAM: Rgb = Rgb::new(196, 214, 236);
/// Darker wake lines on the waterline.
const FOAM_DARK: Rgb = Rgb::new(150, 176, 210);
/// Foam piled at the bow.
const BOW_FOAM: Rgb = Rgb::new(214, 228, 244);

/// One ship to draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShipDraw {
    /// How the ship looks.
    pub look: ShipLook,
    /// World x of the middle of the hull.
    pub x: Fx,
    /// World y of the waterline.
    pub y: Fx,
    /// Faces left instead of right.
    pub mirror: bool,
    /// Leaves a wake and shows bow foam.
    pub wake: bool,
    /// Rides at anchor with a cable from the bow.
    pub cable: bool,
    /// Offsets the bob so ships do not rise together, in radians.
    pub phase: Fx,
    /// Stays the same for one ship across frames, so a tracker can follow it.
    pub key: u64,
    /// What its effects are drawn from.
    pub fx: ShipFx,
}

/// Where a ship ended up, in screen pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawnShip {
    /// Left edge of the sprite.
    pub x0: i32,
    /// Top row of the sprite.
    pub top: i32,
    /// Right edge of the sprite.
    pub x1: i32,
    /// The waterline row at rest, before the bob.
    pub waterline: i32,
    /// Where the spotlight lands: the middle of the hull, just above the water.
    pub spot: (i32, i32),
    /// The box of the hull and of the masts and sails standing over it, at rest: the hull's
    /// columns, so no bowsprit, jib or bow rope; no bob, flag, shadow, reflection, wake, glow,
    /// ice collar or dory. Inside the sprite's box, which has room round the drawing, and what
    /// a mark round the ship is centred on. A ship with cold in its cache is the exception:
    /// its box is the grown block of ice crystal's joined to the hull's, so it holds the whole
    /// block, which stands out past the sprite's box on the top and the sides, and its middle
    /// is the block's, a little towards the bow of the hull's.
    pub body: Rect,
    /// What `body` is without the ice: the hull's box, which no cold grows or shrinks, so
    /// what hangs from a ship's foot stays put as its cache cools.
    pub bare: Rect,
}

/// Ship sprites built for earlier frames, so a ship that looks as it did last frame is not
/// drawn from scratch again. Holds at most one sprite per ship of the last frame.
#[derive(Debug, Default)]
pub struct SpriteCache {
    /// The sprites the last frame used.
    kept: Vec<Built>,
    /// The flag each ship of the last frame flew, one entry per ship drawn.
    hoists: Vec<Hoist>,
}

/// The signal flag one ship showed on a frame and, while it is still running up, when it was
/// first shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Hoist {
    /// The ship's `ShipDraw::key`.
    key: u64,
    /// The flag it showed; `None` for no flag.
    flag: Option<Rgb>,
    /// The scene time the flag began to run up; `None` once it is at the top.
    since: Option<Fx>,
}

impl Hoist {
    /// How far up the halyard the flag is at scene time `time`, `0..=ONE`: an ease-out over
    /// `HOIST_MS`, so the flag slows as it reaches the top.
    fn raised(&self, time: Fx) -> Fx {
        let Some(gone) = self.since.and_then(|since| hoist_ms(since, time)) else {
            return ONE;
        };
        let left = ONE - i32::try_from(gone * i64::from(ONE) / HOIST_MS).unwrap_or(ONE);
        ONE - left * left / ONE
    }
}

/// Milliseconds from scene time `since` to `time`, while a hoist begun at `since` is still
/// running. `None` once `HOIST_MS` have passed, and when the scene clock has wrapped in
/// between: then the flag is simply at the top.
fn hoist_ms(since: Fx, time: Fx) -> Option<i64> {
    let gone = (i64::from(time) - i64::from(since)) * 1000 / 256;
    (0..HOIST_MS).contains(&gone).then_some(gone)
}

impl SpriteCache {
    /// What the ship `key` showing `flag` at scene time `time` is doing with it. A ship drawn
    /// last frame that shows a new flag begins to hoist it now; one that shows the same flag
    /// carries on; one not drawn last frame has its flag at the top already, so nothing
    /// hoists when the picture opens or a ship comes back into it.
    fn hoist(&self, key: u64, flag: Option<Rgb>, time: Fx) -> Hoist {
        let since = match self.hoists.iter().find(|h| h.key == key) {
            Some(last) if last.flag == flag => last.since.filter(|&s| hoist_ms(s, time).is_some()),
            Some(_) if flag.is_some() => Some(time),
            _ => None,
        };
        Hoist { key, flag, since }
    }

    /// The flags on their way up without any built sprite: all that a scene made again from
    /// nothing still needs of this.
    #[cfg(test)]
    pub(crate) fn hoists_alone(&self) -> SpriteCache {
        SpriteCache {
            kept: Vec::new(),
            hoists: self.hoists.clone(),
        }
    }

    /// The sprite of `draw` as `look` with a hull `len` pixels long: taken out of the cache if
    /// it is there, built otherwise.
    fn take(&mut self, len: i32, draw: &ShipDraw, look: ShipLook) -> Built {
        let same = |b: &Built| b.len == len && b.mirror == draw.mirror && b.look == look;
        match self.kept.iter().position(same) {
            Some(at) => self.kept.swap_remove(at),
            None => Built::new(len, draw.mirror, look),
        }
    }
}

/// One ship's sprite, built for a hull length, a look and a facing.
#[derive(Debug)]
struct Built {
    /// Hull length in pixels.
    len: i32,
    /// The look it was built for.
    look: ShipLook,
    /// Faces left.
    mirror: bool,
    /// The sprite, already mirrored if the ship faces left.
    sprite: Sprite,
    /// Lantern points on the sprite.
    lanterns: Vec<(i32, i32)>,
    /// The hull's first and last columns on the sprite.
    hull: (i32, i32),
    /// Where the signal flag runs on the sprite, mirrored with it.
    halyard: Halyard,
    /// The sprite frosted by this share, kept while the share stays the same: frosting copies
    /// and rewrites every pixel, and a frozen ship's share is the same for most of its life.
    frosted: Option<(u16, Sprite)>,
    /// The crystal round the sprite and the view scale it was made for, kept like `frosted`:
    /// a cold ship's outline never changes, and making it walks every column.
    crystal: Option<(i32, Option<Shape>)>,
}

impl Built {
    /// Makes [`Built::sprite_at`] hold the sprite frosted by `share`; nothing at 0.
    fn frost(&mut self, share: u16) {
        if share > 0 && self.frosted.as_ref().is_none_or(|(s, _)| *s != share) {
            let mut sprite = self.sprite.clone();
            frost_sprite(&mut sprite, share, self.len);
            self.frosted = Some((share, sprite));
        }
    }

    /// The crystal round the sprite on a view of scale `k`, made the first time it is asked for.
    fn crystal(&mut self, k: i32) -> Option<&Shape> {
        if self.crystal.as_ref().is_none_or(|(at, _)| *at != k) {
            self.crystal = Some((k, Shape::around(&self.sprite, (0, 0), k)));
        }
        self.crystal.as_ref().and_then(|(_, shape)| shape.as_ref())
    }

    /// The sprite to draw at frost `share`, which [`Built::frost`] must have been given.
    fn sprite_at(&self, share: u16) -> &Sprite {
        match &self.frosted {
            Some((s, frosted)) if share > 0 && *s == share => frosted,
            _ => &self.sprite,
        }
    }

    /// Builds the sprite of `look` with a hull `len` pixels long. The signal flag is left off
    /// it: the flag moves every few ticks and is drawn over the sprite, so the sprite can be
    /// kept.
    fn new(len: i32, mirror: bool, look: ShipLook) -> Built {
        let made = ship_sprite_unflagged(len, &look);
        let mut halyard = made.halyard;
        let (sprite, lanterns) = oriented(made, mirror);
        let (tw, th) = (sprite.width(), sprite.height());
        if mirror {
            halyard.x = tw - 1 - halyard.x;
        }
        // The hull is what touches the water: the two bottom rows.
        let solid = |tx: i32| sprite.get(tx, th - 1).or(sprite.get(tx, th - 2)).is_some();
        let hull: Vec<i32> = (0..tw).filter(|&tx| solid(tx)).collect();
        Built {
            len,
            look,
            mirror,
            hull: (
                hull.first().copied().unwrap_or(0),
                hull.last().copied().unwrap_or(tw - 1),
            ),
            sprite,
            lanterns,
            halyard,
            frosted: None,
            crystal: None,
        }
    }
}

/// A ship's sprite and where it sits on this frame.
struct Placed<'a> {
    /// The sprite, already mirrored if the ship faces left.
    sprite: &'a Sprite,
    /// Left edge on the canvas.
    x: i32,
    /// Waterline row this frame, bob included.
    wl: i32,
    /// The hull's first column on the canvas.
    hx0: i32,
    /// The hull's last column on the canvas.
    hx1: i32,
    /// Faces left.
    mirror: bool,
}

impl Placed<'_> {
    /// Top row of the sprite on the canvas.
    fn top(&self) -> i32 {
        self.wl - self.sprite.height() + 1
    }

    /// The stern column and the direction a wake trails in (+1 right, -1 left).
    fn stern(&self) -> (i32, i32) {
        if self.mirror {
            (self.hx1, 1)
        } else {
            (self.hx0, -1)
        }
    }

    /// The bow column.
    fn bow(&self) -> i32 {
        if self.mirror { self.hx0 } else { self.hx1 }
    }
}

/// Draws `ships`, far ones first so near ones cover them, and returns their boxes in input
/// order. The water the dories keep to is read afresh, and only when a dory is out.
pub fn paint_fleet(
    canvas: &mut Canvas,
    view: &View,
    ships: &[ShipDraw],
    time: Fx,
) -> Vec<DrawnShip> {
    let water = if ships.iter().all(all_aboard) {
        Water::default()
    } else {
        Water::for_view(view)
    };
    paint_fleet_cached(
        canvas,
        view,
        &water,
        ships,
        time,
        &mut SpriteCache::default(),
    )
}

/// `paint_fleet` with the dories on `water`, `view`'s own, reusing the sprites in `cache` and
/// leaving in it the ones this frame used.
pub fn paint_fleet_cached(
    canvas: &mut Canvas,
    view: &View,
    water: &Water,
    ships: &[ShipDraw],
    time: Fx,
    cache: &mut SpriteCache,
) -> Vec<DrawnShip> {
    let mut order: Vec<usize> = (0..ships.len()).collect();
    order.sort_by_key(|&i| ships[i].y);
    let mut drawn = vec![None; ships.len()];
    let mut dories = vec![Vec::new(); ships.len()];
    let mut used = Vec::with_capacity(ships.len());
    let mut hoists = Vec::with_capacity(ships.len());
    for i in order {
        let draw = &ships[i];
        let look = swept_look(&draw.look, &draw.fx);
        let hoist = cache.hoist(draw.key, look.flag, time);
        let mut built = cache.take(view.len(hull_len(draw.look.rig), 9), draw, look);
        let d = ship_on_sea(canvas, view, draw, &mut built, (time, hoist.raised(time)));
        dories[i] = paint_dories(canvas, view, water, draw, &d, time);
        drawn[i] = Some(d);
        used.push(built);
        hoists.push(hoist);
    }
    cache.kept = used;
    cache.hoists = hoists;
    let drawn: Vec<DrawnShip> = drawn.into_iter().flatten().collect();
    paint_catch(canvas, view, ships, &drawn, &dories, time);
    for (draw, d) in ships.iter().zip(&drawn) {
        if let Some(ms) = draw.fx.error_ms {
            paint_flare(canvas, view, d, ms);
        }
    }
    drawn
}

/// The sprite flipped, with its lantern points, when `mirror`.
fn oriented(s: ShipSprite, mirror: bool) -> (Sprite, Vec<(i32, i32)>) {
    if !mirror {
        return (s.sprite, s.lanterns);
    }
    let w = s.sprite.width();
    let lanterns = s.lanterns.iter().map(|&(x, y)| (w - 1 - x, y)).collect();
    (s.sprite.flip_h(), lanterns)
}

/// The signal flag of the ship `built`, drawn over its sprite at `placed`: the staff, and the
/// cloth `raised` of the way up the halyard (`ONE` is the top) with its fold in pose `pose`.
/// It flies towards the bow, so to the left on a ship that faces left.
fn signal_flag(canvas: &mut Canvas, placed: &Placed, built: &Built, raised: Fx, pose: i32) {
    let Some(colour) = built.look.flag else {
        return;
    };
    let run = built.halyard;
    let (x, top) = (placed.x + run.x, placed.top());
    let row = run.deck + (run.top - run.deck) * raised / ONE;
    let dir = if placed.mirror { -1 } else { 1 };
    let put = &mut |px, py, c| canvas.set(px, py, c);
    flag::staff(put, x, top + run.top, top + run.mast_top);
    flag::cloth(put, (x, top + row), dir, built.len, colour, pose);
}

/// The pose of a flag's fold at scene time `time` for the ship `key`, which sets the pose it
/// starts in so that a fleet's flags do not move as one. Taken to the nearest quarter of a
/// pose's time: a tick's time is rounded down to 1/256 s on its way here, and must not fall
/// back into the pose before.
fn flag_pose(time: Fx, key: u64) -> i32 {
    let ms = i64::from(time) * 1000 / 256;
    let turn = (ms + RIPPLE_MS / 4) / RIPPLE_MS + i64::try_from(key % 4).unwrap_or(0);
    i32::try_from(turn.rem_euclid(i64::from(flag::POSES))).unwrap_or(0)
}

/// Draws one ship, from the sprite `built` for it, with everything around it, at scene time
/// `now.0` with its signal flag `now.1` of the way up its halyard.
fn ship_on_sea(
    canvas: &mut Canvas,
    view: &View,
    draw: &ShipDraw,
    built: &mut Built,
    now: (Fx, Fx),
) -> DrawnShip {
    let (time, raised) = now;
    let share = draw.fx.frozen_ms.map_or(0, frost_share);
    built.frost(share);
    let ice = (draw.fx.cold > 0)
        .then(|| built.crystal(view.k).cloned())
        .flatten();
    let built = &*built;
    let sprite = built.sprite_at(share);
    let (tw, th) = (sprite.width(), sprite.height());
    let (sx, rest) = view.to_screen(draw.x, draw.y);
    // Locked in ice from the first of it: a crystal riding the swell would redraw every cell of
    // its block at each step (about 2 KB a frame over twelve ships, on a budget with 900 B to spare).
    let bob = if draw.fx.frozen_ms.is_some() || draw.fx.cold > 0 {
        0
    } else {
        bob_row(BOB_RATE, view.k, draw.phase, time)
    };
    let mid = 3 + built.len / 2;
    let x = sx - if draw.mirror { tw - 1 - mid } else { mid };
    let placed = Placed {
        x,
        wl: rest + bob,
        hx0: x + built.hull.0,
        hx1: x + built.hull.1,
        mirror: draw.mirror,
        sprite,
    };
    around::shadow(canvas, view, &placed);
    around::reflection(canvas, view, &placed);
    if draw.wake {
        // On the water at rest: foam lies on the sea and does not rise and fall with the hull.
        let level = Placed { wl: rest, ..placed };
        around::wake(canvas, view, &level);
    }
    if draw.cable {
        around::cable(canvas, view, &placed);
    }
    canvas.paste(placed.sprite.pixels(), tw, (placed.x, placed.top()));
    if let Some(ice) = &ice {
        let at = (placed.x, placed.top());
        paint_crystal(canvas, view, ice, at, draw.fx.cold, (draw.key, time));
    }
    signal_flag(canvas, &placed, built, raised, flag_pose(time, draw.key));
    let (x0, top, x1) = (x, rest - th + 1, x + tw - 1);
    // The bowsprit, the jib and the rope to the bow stand out past the hull, so the body is the
    // hull's columns: a box that held them would be centred on the bow tip, not the ship.
    let hull_box = sprite.bounds_in(built.hull).map_or(
        Rect {
            x0: x + built.hull.0,
            y0: top,
            x1: x + built.hull.1,
            y1: rest,
        },
        |(bx0, by0, bx1, by1)| Rect {
            x0: x + bx0,
            y0: top + by0,
            x1: x + bx1,
            y1: top + by1,
        },
    );
    // A cold ship's marker goes round the whole block of ice, which stands out past the hull and
    // is the thing to be seen; the box is the grown crystal's joined to the hull's, so it does
    // not creep as the ice rises, and its middle is the block's, not the hull's.
    let body = ice
        .as_ref()
        .map_or(hull_box, |shape| hull_box.union(shape.reach((x0, top))));
    let drawn = DrawnShip {
        x0,
        top,
        x1,
        waterline: rest,
        spot: (
            i32::midpoint(placed.hx0, placed.hx1),
            rest - view.len(fx(5), 1),
        ),
        body,
        bare: hull_box,
    };
    paint_ice_collar(canvas, view, &drawn, share);
    if let Some(ms) = draw.fx.error_ms {
        paint_fire(canvas, view, &drawn, bob, draw.key, ms, time);
    }
    around::glow(canvas, view, &placed, &built.lanterns);
    drawn
}
