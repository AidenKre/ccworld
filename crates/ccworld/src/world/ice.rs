//! The sea ice: pack ice closing in from the picture's sea edges as a share from 0 to
//! `ICE_FULL` grows, with a ragged edge that never shimmers, a lighter rim, crack lines and
//! loose floes just outside it, and the floes a thaw strews over the water it opens.
//!
//! Every function is a pure function of the view, the land mask and the share; the scene
//! caches the layer and times the thaw. The ice lies on sea pixels only: never on land, never
//! above the horizon.
//!
//! Must not know: sessions, what the share measures, files, cells.

#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

use super::canvas::Alpha;
use super::fixed::{Fx, HALF, ONE, fx, line_points};
use super::geo::{LandMask, View};
use super::rng::hash2;

/// The share at which the ice reaches its marks; any larger share is taken as this.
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
/// Where the full ice ends, in world units: x from the left and from the right, y from the
/// horizon and from the bottom. Every fishing slot centre lies inside, every anchorage and
/// pier slot centre outside, so the harbour stays readable.
const MARKS: [Fx; 4] = [fx(15), fx(278), fx(8), fx(192)];
/// The ragged edge strays up to 4 world units either way, straight between stops 5 apart.
const RAG_STEP: Fx = fx(5);
/// A reach below which the raggedness shrinks with it, so a low share starts as a thin
/// crust instead of a 4-unit band at once, and more share still never thaws a pixel.
const RAG_FULL: Fx = fx(16);
/// Width of the corner rounding, in reaches: where two edges' distances are this close, the
/// ice fills in the corner (a polynomial smooth minimum, whose dip is a quarter of this).
const ROUND: i64 = HALF as i64;
/// Width of the band of loose floes outside the edge, in world units.
const BAND: Fx = fx(12);
/// One loose floe in this many pixels of the band at k = 1; a thaw strews three times as many.
const FLOE_ODDS: u32 = 90;
/// One crack in this many pack pixels at k = 1.
const CRACK_ODDS: u32 = 90;
/// Seeds of the raggedness of the left, right, top and bottom edges, the cracks and the floes.
const SEEDS: [u64; 6] = [41, 42, 43, 44, 45, 46];

/// The ice's edges (world x of the left and right, world y of the horizon and bottom) and
/// how far it reaches in from each, in world units, for one share.
struct Field([Fx; 4], [Fx; 4]);

impl Field {
    /// The field at `share`, every reach grown by `grow`; `None` for no ice.
    fn new(view: &View, share: u16, grow: Fx) -> Option<Field> {
        let (left, top) = view.to_world(0, view.hz);
        let (right, bottom) = view.to_world(view.w, view.bottom);
        let edge = [left, right, top, bottom];
        let share = i64::from(share.min(ICE_FULL));
        let reach = std::array::from_fn(|i| {
            let full = i64::from(MARKS[i].abs_diff(edge[i]));
            Fx::try_from(full * share / i64::from(ICE_FULL)).unwrap_or(0) + grow
        });
        (share > 0).then_some(Field(edge, reach))
    }

    /// Whether the world point is inside, with the edges' raggedness `rag` there.
    fn holds(&self, wx: Fx, wy: Fx, rag: [Fx; 4]) -> bool {
        let Field(e, reach) = self;
        // Each edge's distance in reaches, in 1/256: below ONE is inside its band.
        let u = |i: usize, d: Fx| {
            let r = i64::from(reach[i].max(1));
            let rag = i64::from(rag[i]) * r.min(i64::from(RAG_FULL)) / i64::from(RAG_FULL);
            (i64::from(d) + rag) * i64::from(ONE) / r
        };
        let ux = u(0, wx - e[0]).min(u(1, e[1] - wx));
        let uy = u(2, wy - e[2]).min(u(3, e[3] - wy));
        let h = (ROUND - (ux - uy).abs()).max(0);
        ux.min(uy) - h * h / (4 * ROUND) < i64::from(ONE)
    }
}

/// How far edge `edge` strays at `along` world units along it: fixed per position, so the
/// edge is ragged but still.
fn ragged(edge: usize, along: Fx) -> Fx {
    let stop = |i: i32| fx(i32::try_from(hash2(SEEDS[edge], i, 0) % 9).unwrap_or(4) - 4);
    let i = along.div_euclid(RAG_STEP);
    let (a, b) = (stop(i), stop(i + 1));
    a + (b - a) * along.rem_euclid(RAG_STEP) / RAG_STEP
}

/// Whether the world point lies within the ice at `share` with every reach grown by `grow`.
fn within(view: &View, share: u16, grow: Fx, wx: Fx, wy: Fx) -> bool {
    let rag = [ragged(0, wy), ragged(1, wy), ragged(2, wx), ragged(3, wx)];
    Field::new(view, share, grow).is_some_and(|f| f.holds(wx, wy, rag))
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
#[derive(Clone, Copy, PartialEq, Eq)]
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
            let rim = open(x + 1, y) || open(x - 1, y) || open(x, y + 1) || open(x, y - 1);
            (zones[i] == Zone::Pack).then_some(if rim { RIM } else { FILL })
        })
        .collect();
    // Odds per pixel, so a fine picture has as many cracks and floes as a coarse one.
    let area = u32::try_from(view.k * view.k).unwrap_or(1);
    for (i, &z) in zones.iter().enumerate() {
        let (x, y) = xy(i);
        let h = hash2(SEEDS[4], x, y);
        if z == Zone::Pack && h.is_multiple_of(CRACK_ODDS * area) {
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
        let h = hash2(SEEDS[5], x, y);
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

/// What every pixel holds. The raggedness is worked out once per row and column, and a
/// pixel outside the widest field is not looked at again.
fn zones(view: &View, mask: &LandMask, share: u16, from: u16) -> Vec<Zone> {
    let mut zones = vec![Zone::Clear; usize::try_from(view.w * view.h).unwrap_or(0)];
    let Some(outer) = Field::new(view, share.max(from), BAND) else {
        return zones;
    };
    let fields = [
        (Field::new(view, share, 0), Zone::Pack),
        (Field::new(view, share, BAND), Zone::Loose),
        (
            Field::new(view, from, 0).filter(|_| from > share),
            Zone::Thawed,
        ),
    ];
    let cols: Vec<(Fx, Fx, Fx)> = (0..view.w)
        .map(|x| view.to_world(x, 0).0)
        .map(|wx| (wx, ragged(2, wx), ragged(3, wx)))
        .collect();
    for (y, row) in (0..).zip(zones.chunks_mut(cols.len().max(1))) {
        let wy = view.to_world(0, y).1;
        let (rl, rr) = (ragged(0, wy), ragged(1, wy));
        for ((x, &(wx, rt, rb)), z) in (0..).zip(&cols).zip(row) {
            let inside = |f: &Field| f.holds(wx, wy, [rl, rr, rt, rb]);
            let sea = view.hz < y && y <= view.bottom && !mask.is_land(x, y);
            if sea && inside(&outer) {
                let hit = fields.iter().find(|(f, _)| f.as_ref().is_some_and(inside));
                *z = hit.map_or(Zone::Clear, |&(_, zone)| zone);
            }
        }
    }
    zones
}
