//! Places and draws every ship on the sea: shadow, reflection, wake, anchor cable, lantern
//! glow and a gentle bob. Returns each ship's box in screen pixels for labels and selection.
//! For a terminal that lays pictures over its cells, the ships are not painted: what rides
//! with each hull is handed out as pictures instead (docs/decisions/0183).
//!
//! Must not know: sessions, files, cells.

mod around;
#[cfg(test)]
mod body_tests;
mod built;
#[cfg(test)]
mod cache_tests;
#[cfg(test)]
mod frost_cache_tests;
#[cfg(test)]
mod hoist_tests;
mod one;
mod pieces;
#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

use super::canvas::Canvas;
use super::catch::paint_catch;
use super::distress::paint_flare;
use super::dory::{Afloat, Water, all_aboard, place_dories};
use super::effects::ShipFx;
use super::extent::Rect;
use super::fixed::{Fx, ONE, TAU, fx, mul, round, sin};
use super::geo::View;
use super::ship::{ShipLook, flag, hull_len};
use super::sweep::swept_look;

use built::Built;
use one::{Placed, ship_on_sea};
pub use pieces::{FLAG, FLAMES, GLINT, HULL, Piece};
use pieces::{Sink, Stock};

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
    /// The dories of the last frame's ships. They are not painted into it.
    pub(super) afloat: Vec<Afloat>,
    /// Whether the ships are handed out as pictures instead of painted.
    pictured: bool,
    /// The pictures of the last frame's ships, the farthest ship's first; none when painted.
    pieces: Vec<Piece>,
    /// Each pictured ship's key, where its hull is in `pieces` and its sprite in `kept`.
    hulls: Vec<(u64, usize, usize)>,
    /// The pictures ships share or cycle through: flags, flames, the glint.
    stock: Stock,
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
            hoists: self.hoists.clone(),
            pictured: self.pictured,
            ..SpriteCache::default()
        }
    }

    /// Hands the ships out as pictures from the next frame on, or paints them again.
    pub(super) fn picture(&mut self, on: bool) {
        self.pictured = on;
    }

    /// The pictures of the ships of the last frame, the farthest ship's first, and each
    /// ship's in the order they lie on each other; none while the ships are painted.
    pub(super) fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    /// Lets the spotlight's pool round `end` fall on the picture of the hull of the ship
    /// `key`, as [`super::spotlight::paint_pool`] lets it fall on the cells. On the other
    /// pictures it does not fall, and neither does the shaft: they pass behind them.
    pub(super) fn light(&mut self, view: &View, end: (i32, i32), key: u64) {
        let Some(&(_, piece, kept)) = self.hulls.iter().find(|hull| hull.0 == key) else {
            return;
        };
        let body = self
            .kept
            .get_mut(kept)
            .and_then(|built| built.body.as_mut());
        if let (Some(piece), Some(body)) = (self.pieces.get_mut(piece), body) {
            piece.picture = body.lit(view, (end.0 - piece.at.0, end.1 - piece.at.1));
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
    cache.afloat.clear();
    cache.pieces.clear();
    cache.hulls.clear();
    cache.stock.begin();
    let mut hoists = Vec::with_capacity(ships.len());
    for (rank, i) in (0..).zip(order) {
        let draw = &ships[i];
        let look = swept_look(&draw.look, &draw.fx);
        let hoist = cache.hoist(draw.key, look.flag, time);
        let mut built = cache.take(view.len(hull_len(draw.look.rig), 9), draw, look);
        let mut sink = cache.pictured.then(|| {
            cache.hulls.push((draw.key, cache.pieces.len(), used.len()));
            Sink {
                pieces: &mut cache.pieces,
                stock: &mut cache.stock,
                rank,
            }
        });
        let now = (time, hoist.raised(time));
        let d = ship_on_sea(canvas, view, draw, &mut built, now, sink.as_mut());
        let afloat = place_dories(view, water, draw, &d, time);
        dories[i] = afloat.iter().map(|d| d.at).collect();
        cache.afloat.extend(afloat);
        drawn[i] = Some(d);
        used.push(built);
        hoists.push(hoist);
    }
    cache.kept = used;
    cache.hoists = hoists;
    cache.stock.end();
    let drawn: Vec<DrawnShip> = drawn.into_iter().flatten().collect();
    paint_catch(canvas, view, ships, &drawn, &dories, time);
    for (draw, d) in ships.iter().zip(&drawn) {
        if let Some(ms) = draw.fx.error_ms {
            paint_flare(canvas, view, d, ms);
        }
    }
    drawn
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
