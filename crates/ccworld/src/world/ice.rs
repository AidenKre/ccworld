//! The sea ice: pack ice closing in from the picture's sea edges as a share from 0 to
//! `ICE_FULL` grows, leaving one rounded pool of open water round the island that shrinks to
//! nothing at full, with a ragged edge that never shimmers, a lighter rim, crack lines and
//! loose floes just outside it, and the floes a thaw strews over the water it opens. The ice
//! of a start grows in from nothing (`creep`).
//!
//! Every function is a pure function of the view, the land mask and the share; the scene
//! caches the layer and times the thaw. The ice lies on sea pixels only: never on land, never
//! above the horizon.
//!
//! Must not know: sessions, what the share measures, files, cells.

mod creep;
#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

pub use creep::{Creep, GROW_MS, GROW_STEP_MS};

use super::canvas::Alpha;
use super::fixed::{Fx, ONE, fx, hypot, line_points};
use super::geo::{CX, CY, LandMask, View};
use super::rng::hash2;

/// The share at which the whole sea is frozen; any larger share is taken as this.
pub const ICE_FULL: u16 = 1000;
/// How long the ice takes to thaw back after a big drop in the share, in milliseconds.
pub const THAW_MS: u64 = 4_000;
/// How often a thaw redraws the ice, in milliseconds: ten steps, each one rebuild.
pub const THAW_STEP_MS: u64 = 400;

/// The pack's fill.
const FILL: Rgb = Rgb::new(196, 212, 234);
/// Crack lines in the pack, and a floe's second row.
const CRACK: Rgb = Rgb::new(150, 172, 208);
/// The pack's rim against open water, and a floe's top row.
const RIM: Rgb = Rgb::new(206, 220, 240);
/// A floe's shadow: the art's (2, 6, 16) at 0.3 over the sea's middle tone (7, 20, 40). The
/// layer is opaque so it can be cached; the swell under a shadow pixel is hidden.
const SHADOW: Rgb = Rgb::new(5, 16, 33);
/// The ragged edge has this many stops round the pool, straight between them, so it is the
/// same at every share and never shimmers.
const RAG_STOPS: i32 = 128;
/// A pool radius, in world units, below which the raggedness shrinks with it, so the last of
/// the pool closes to nothing instead of leaving ragged specks. It must stay above the 4 units
/// a stop strays, or a larger share could open a pixel.
const RAG_FULL: Fx = fx(48);
/// Width of the band of loose floes outside the edge, in world units.
const BAND: Fx = fx(12);
/// One loose floe in this many pixels of the band at k = 1; a thaw strews three times as many.
const FLOE_ODDS: u32 = 90;
/// One crack in this many pack pixels at k = 1.
const CRACK_ODDS: u32 = 90;
/// Seeds of the raggedness, the cracks and the floes.
const SEEDS: [u64; 3] = [41, 45, 46];

/// Where a world point sits relative to the pool's centre: its distance in world units, its
/// distance on the pool's ellipse (x as is, y stretched by `STRETCH`), and how far the edge
/// strays there.
struct Spot {
    /// Straight distance from the centre.
    len: i64,
    /// Distance on the ellipse, in the units of x.
    oval: i64,
    /// How far the edge strays at this bearing, in world units.
    rag: i64,
}

/// The pool's ellipse is this many times as wide as it is tall (as numerator and denominator):
/// the home island's body is 60 by 23 world units, so the pool keeps an even width of water
/// round it.
const STRETCH: (i32, i32) = (5, 2);
/// The pool's radius on the ellipse, in world units of x, at which its edge has reached the
/// island's coast all round but the harbour bay south of it (whose mouth lies at about 75).
const COAST: i64 = 80 * ONE as i64;
/// The share at which the pool's edge reaches `COAST`. Up to it the open water seen round the
/// island shrinks steadily; past it the edge closes over the bay and the harbour works, which
/// are all the water left to freeze.
const AT_COAST: i64 = 950;

/// The pool's shape for one view: the ellipse distance of the furthest corner of the sea.
#[derive(Clone, Copy)]
struct Shape {
    /// The ellipse distance of the furthest corner of the sea, in world units of x.
    far: i64,
}

impl Shape {
    /// The shape of `view`'s sea.
    fn new(view: &View) -> Shape {
        let (left, top) = view.to_world(0, view.hz);
        let (right, bottom) = view.to_world(view.w, view.bottom);
        let corners = [(left, top), (right, top), (left, bottom), (right, bottom)];
        let far = corners
            .iter()
            .map(|&(x, y)| spot(x, y).oval)
            .max()
            .unwrap_or(0);
        Shape { far }
    }

    /// The pool's radius on the ellipse at `share`, up to `ICE_FULL`: from the furthest corner
    /// to `COAST` by `AT_COAST`, then on to nothing at full, in straight steps of the share.
    fn radius(self, share: i64) -> i64 {
        let coast = COAST.min(self.far);
        let full = i64::from(ICE_FULL);
        if share <= AT_COAST {
            self.far - (self.far - coast) * share / AT_COAST
        } else {
            coast * (full - share) / (full - AT_COAST)
        }
    }
}

/// Where the world point sits.
fn spot(wx: Fx, wy: Fx) -> Spot {
    let (dx, dy) = (wx - CX, wy - CY);
    let stretched = dy.saturating_mul(STRETCH.0) / STRETCH.1;
    Spot {
        len: i64::from(hypot(dx, dy)),
        oval: i64::from(hypot(dx, stretched)),
        rag: i64::from(ragged(bearing(dx, stretched))),
    }
}

/// The bearing of `(dx, dy)` from the centre, from 0 to `RAG_STOPS` stops (in 1/256) once
/// round: a diamond angle, which is cheap and has no seam.
fn bearing(dx: Fx, dy: Fx) -> Fx {
    let (ax, ay) = (i64::from(dx.unsigned_abs()), i64::from(dy.unsigned_abs()));
    let quarter = i64::from(RAG_STOPS / 4 * ONE);
    let t = (ay * quarter).checked_div(ax + ay).unwrap_or(0);
    let turn = match (dx >= 0, dy >= 0) {
        (true, true) => t,
        (false, true) => 2 * quarter - t,
        (false, false) => 2 * quarter + t,
        (true, false) => 4 * quarter - t,
    };
    Fx::try_from(turn).unwrap_or(0)
}

/// How far the edge strays at `along` (in stops, 1/256) round the pool: up to 4 world units
/// either way, fixed per bearing, so the edge is ragged but still.
fn ragged(along: Fx) -> Fx {
    let stop = |i: i32| {
        let h = hash2(SEEDS[0], i.rem_euclid(RAG_STOPS), 0) % 9;
        fx(i32::try_from(h).unwrap_or(4) - 4)
    };
    let i = along.div_euclid(ONE);
    let (a, b) = (stop(i), stop(i + 1));
    a + (b - a) * along.rem_euclid(ONE) / ONE
}

/// The ice for one share: the pool's ellipse radius, in the units of x, and how far the ice is
/// grown into it, in world units.
struct Field {
    /// The pool's radius on the ellipse at this share.
    radius: i64,
    /// World units of extra ice all round the pool's edge.
    grow: i64,
}

impl Field {
    /// The field at `share` with the pool shrunk by `grow` all round; `None` for no ice.
    fn new(pool: Shape, share: u16, grow: Fx) -> Option<Field> {
        let part = i64::from(share.min(ICE_FULL));
        let radius = pool.radius(part);
        (part > 0).then_some(Field {
            radius,
            grow: i64::from(grow),
        })
    }

    /// Whether the spot is under this ice: outside the pool. The pool's radius along the
    /// spot's bearing is the ellipse radius turned into world units there; the edge strays by
    /// the spot's raggedness, less while that radius is below `RAG_FULL`. A larger share only
    /// ever shrinks the radius, and the edge moves with it because the stray is smaller than
    /// `RAG_FULL`, so no pixel opens.
    fn holds(&self, s: &Spot) -> bool {
        let reach = (self.radius * s.len)
            .checked_div(s.oval)
            .unwrap_or(self.radius);
        let reach = (reach - self.grow).max(0);
        let full = i64::from(RAG_FULL);
        s.len + s.rag * reach.min(full) / full >= reach
    }
}

/// Whether the world point lies within the ice at `share` with the pool shrunk by `grow`.
fn within(view: &View, share: u16, grow: Fx, wx: Fx, wy: Fx) -> bool {
    let pool = Shape::new(view);
    Field::new(pool, share, grow).is_some_and(|f| f.holds(&spot(wx, wy)))
}

/// Whether the world point is under the pack ice at `share`: the edge rule the layer draws.
pub fn is_iced(view: &View, share: u16, wx: Fx, wy: Fx) -> bool {
    within(view, share, 0, wx, wy)
}

/// The ice at `share` as a picture of `view`'s size, row-major; `None` leaves the pixel to
/// the sea. Pack ice with a lighter rim and cracks, and loose floes in a band outside it.
pub fn ice_layer(view: &View, mask: &LandMask, share: u16) -> Vec<Option<Rgb>> {
    thaw_layer(view, mask, share, share, 0)
}

/// What a pixel holds: clear (land, sky or open water), pack ice, the band of loose floes
/// outside it, or water a thaw has opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Zone {
    Clear,
    Pack,
    Loose,
    Thawed,
}

/// The layer at `share` during a thaw from `from`: `ice_layer(share)`, with floes strewn
/// over the water that has opened since `from`, `kept` (in 1/256) of them still there.
pub fn thaw_layer(
    view: &View,
    mask: &LandMask,
    share: u16,
    from: u16,
    kept: Alpha,
) -> Vec<Option<Rgb>> {
    let zones = zones(view, mask, share, from);
    let at = |x: i32, y: i32| {
        let sea = (0..view.w).contains(&x) && view.hz < y && y <= view.bottom;
        sea.then(|| usize::try_from(y * view.w + x).ok()).flatten()
    };
    let open = |x, y| at(x, y).is_some_and(|i| zones[i] != Zone::Pack && !mask.is_land(x, y));
    let xy = |i: usize| {
        let i = i32::try_from(i).unwrap_or(0);
        (i % view.w, i / view.w)
    };
    let mut out: Vec<Option<Rgb>> = (0..zones.len())
        .map(|i| {
            let (x, y) = xy(i);
            (zones[i] == Zone::Pack).then(|| {
                let rim = open(x + 1, y) || open(x - 1, y) || open(x, y + 1) || open(x, y - 1);
                if rim { RIM } else { FILL }
            })
        })
        .collect();
    // Odds per pixel, so a fine picture has as many cracks and floes as a coarse one.
    let area = u32::try_from(view.k * view.k).unwrap_or(1);
    for (i, &z) in zones.iter().enumerate() {
        let (x, y) = xy(i);
        // Only pack ice cracks and only the other zones strew floes.
        if z == Zone::Clear {
            continue;
        }
        if z == Zone::Pack {
            let h = hash2(SEEDS[1], x, y);
            if h.is_multiple_of(CRACK_ODDS * area) {
                // A straight crack of 3 to 8 pixels (times k), over the fill only.
                let len = view.k * (3 + i32::try_from((h >> 8) % 6).unwrap_or(0));
                let dy = i32::try_from((h >> 16) % 5).unwrap_or(2) - 2;
                line_points((x, y), (x + len, y + dy * len / 4), &mut |x, y| {
                    if let Some(p) = at(x, y).and_then(|j| out.get_mut(j))
                        && *p == Some(FILL)
                    {
                        *p = Some(CRACK);
                    }
                });
            }
            continue;
        }
        let h = hash2(SEEDS[2], x, y);
        let loose = z == Zone::Loose && h.is_multiple_of(FLOE_ODDS * area);
        let strewn = z == Zone::Thawed && h.is_multiple_of(FLOE_ODDS * area / 3);
        if loose || (strewn && u32::from(kept) > h >> 24) {
            // A floe: a light top row, a darker one under it and a shadow, on open sea only.
            let w = view.len(fx(3 + i32::try_from((h >> 8) % 5).unwrap_or(0)), 3);
            let rows = [(0, w, RIM), (1, w - 1, CRACK), (2, w, SHADOW)];
            for (dy, (x0, x1, col)) in (0..).zip(rows) {
                for xx in x + x0..=x + x1 {
                    if let Some(j) = at(xx, y + dy).filter(|_| open(xx, y + dy)) {
                        out[j] = Some(col);
                    }
                }
            }
        }
    }
    out
}

/// The squared distances on the pool's ellipse beyond which a pixel's zone follows from its
/// distance alone, without working out its spot (which costs two square roots a pixel and
/// was most of the time of a layer).
struct Sure {
    /// Below this, and not too near the centre, the pixel is clear.
    clear: u64,
    /// From this on the pixel is pack ice; `None` when there is no pack ice.
    pack: Option<u64>,
}

/// Nearer than this to the centre, in the units of x, a pixel is always worked out: the
/// rounding of its two lengths is no longer small against the margins.
const NEAR: u64 = 2_048;

impl Sure {
    /// What is sure of the pixels, given the widest field and the pack ice's.
    ///
    /// The edge strays at most `4 * ONE` from the radius along the bearing, and the length of
    /// a spot is at least 0.4 of its distance on the ellipse (`STRETCH` is 5 to 2), so a spot
    /// lies in the ice at least 3 stray units past the radius and outside it that far, plus the
    /// grow, short of it. Each margin takes 1/128 of the radius for the rounding of the lengths.
    fn new(outer: &Field, pack: Option<&Field>) -> Sure {
        let stray = i64::from(4 * ONE) + 1;
        let margin = |f: &Field, extra: i64| 3 * (stray + extra + f.radius / 128 + 16);
        let squared = |d: i64| u64::try_from(d.max(0)).unwrap_or(0).pow(2);
        Sure {
            clear: squared(outer.radius - margin(outer, outer.grow)),
            pack: pack.map(|f| squared(f.radius + margin(f, 0))),
        }
    }
}

#[cfg(test)]
thread_local! {
    /// How many pixels the zones of this thread had to work the spot out of.
    static WORKED_OUT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// What every pixel holds.
fn zones(view: &View, mask: &LandMask, share: u16, from: u16) -> Vec<Zone> {
    zones_with(view, mask, share, from, true)
}

/// [`zones`], working every pixel's spot out when not `trust_distance`, which is the rule the
/// distances of [`Sure`] are tested against. A pixel outside the widest field is not looked at
/// again.
fn zones_with(
    view: &View,
    mask: &LandMask,
    share: u16,
    from: u16,
    trust_distance: bool,
) -> Vec<Zone> {
    let mut zones = vec![Zone::Clear; usize::try_from(view.w * view.h).unwrap_or(0)];
    let pool = Shape::new(view);
    let Some(outer) = Field::new(pool, share.max(from), BAND) else {
        return zones;
    };
    let fields = [
        (Field::new(pool, share, 0), Zone::Pack),
        (Field::new(pool, share, BAND), Zone::Loose),
        (
            Field::new(pool, from, 0).filter(|_| from > share),
            Zone::Thawed,
        ),
    ];
    let sure = if trust_distance {
        Sure::new(&outer, fields[0].0.as_ref())
    } else {
        Sure {
            clear: 0,
            pack: None,
        }
    };
    let cols: Vec<Fx> = (0..view.w).map(|x| view.to_world(x, 0).0).collect();
    for (y, row) in (0..).zip(zones.chunks_mut(cols.len().max(1))) {
        if !(view.hz < y && y <= view.bottom) {
            continue;
        }
        let wy = view.to_world(0, y).1;
        let stretched = i64::from((wy - CY).saturating_mul(STRETCH.0) / STRETCH.1);
        for ((x, &wx), z) in (0..).zip(&cols).zip(row) {
            if mask.is_land(x, y) {
                continue;
            }
            let oval = u64::try_from(i64::from(wx - CX).pow(2) + stretched.pow(2)).unwrap_or(0);
            if NEAR * NEAR <= oval && oval < sure.clear {
                continue;
            }
            if sure.pack.is_some_and(|from| oval >= from) {
                *z = Zone::Pack;
                continue;
            }
            #[cfg(test)]
            WORKED_OUT.with(|n| n.set(n.get() + 1));
            let spot = spot(wx, wy);
            if outer.holds(&spot) {
                let hit = fields
                    .iter()
                    .find(|(f, _)| f.as_ref().is_some_and(|f| f.holds(&spot)));
                *z = hit.map_or(Zone::Clear, |&(_, zone)| zone);
            }
        }
    }
    zones
}
