//! The land, the snow on it and the harbour works: snow shading, the crag's rock face, the
//! timber quay and sea cliff, footpaths, street lamps, the breakwater, wharves and finger piers.
//!
//! Both layers are painted once per size by the scene and are pure functions of the view and
//! the land mask. Colours and alphas are the art's, as `Rgb` and 1/256 fractions.
//!
//! Must not know: sessions, files, cells.

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use ccworld_term::Rgb;

use super::canvas::{Alpha, Canvas, mix, shade};
use super::fixed::{Fx, ONE, div, floor, fx, mul, round, sin, sqrt};
use super::geo::isles::{Lookup, Shown};
use super::geo::{
    BAY, BODY, Ellipse, ISLE, ISLETS, LAMPS, LandMask, PATHS, SNOW, SNOW_SHADE, View, inside,
};
use super::rng::{Rng, hash2};

/// The wharves as (west x, east x, y) in world units, one on each flank of the island.
pub const WHARVES: &[(Fx, Fx, Fx)] = &[(fx(34), fx(82), fx(77)), (fx(204), fx(240), fx(77))];

/// The breakwater's centre line from the shore to its tip, sampled at every ninth of the 46
/// steps of `mole_point`, for berths along it.
pub const BREAKWATER: &[(Fx, Fx)] = &[
    (23552, 25088),
    (24576, 33536),
    (34048, 33536),
    (43668, 33536),
    (52992, 33536),
    (62464, 33536),
];

/// The finger piers in the bay as (west x, shore y, end y, width), in world units.
pub const PIERS: [(Fx, Fx, Fx, i32); 2] = [
    (fx(108), fx(99), fx(111), 3),
    (fx(155), fx(101), fx(112), 5),
];

/// The breakwater's tip, where its green light stands.
const MOLE_TIP: (Fx, Fx) = (fx(242), fx(130));

/// The seed of the land's speckle and loose rock.
const SEED: u64 = 7;
/// Steps of the art's mole loop.
const MOLE_STEPS: i32 = 46;
/// Loose rocks scattered at k = 1: 34 * (1 + 2 * 0.8), rounded.
const ROCKS: i32 = 88;
/// The warm light of a lamp's flame.
const GOLD: Rgb = Rgb::new(255, 214, 110);
/// The glow round a lamp.
const AMBER: Rgb = Rgb::new(255, 196, 92);
/// The shadow side of a pier or wharf, and the water under it.
const WATER_DARK: Rgb = Rgb::new(3, 8, 18);
/// Dark timber, for posts.
const POST: Rgb = Rgb::new(58, 44, 32);
/// The pale ice and frost that edge the land.
const FROST: Rgb = Rgb::new(196, 212, 234);
/// The path colour trodden into the snow.
const PATH: Rgb = Rgb::new(146, 164, 198);

/// A fraction `n / d` as `Fx`.
fn frac(n: i32, d: i32) -> Fx {
    div(fx(n), fx(d))
}

/// A modulus for pixel patterns that stays in `0..m` for negative `v`.
fn pat(v: i32, m: i32) -> i32 {
    v.rem_euclid(m)
}

/// Paints the land, its snow and shading, rock faces, shore edges, paths and lamps.
pub fn paint_snow(c: &mut Canvas, view: &View, mask: &LandMask) {
    let mut rng = Rng::new(SEED);
    land_fill(c, view, mask, &mut rng);
    crag_face(c, view, mask);
    shore_edge(c, view, mask);
    paths(c, view);
    loose_rock(c, view, mask, &mut rng);
}

/// The snow of every land pixel, shaded toward the south-east of its landmass and speckled,
/// with a line of ice on the sea pixel above the far shore.
fn land_fill(c: &mut Canvas, view: &View, mask: &LandMask, rng: &mut Rng) {
    let (lo, hi) = (frac(45, 100), frac(75, 100));
    let mut isles = Lookup::new(Shown::of(view));
    for y in view.hz + 1..=view.bottom {
        for x in 0..view.w {
            let Some(who) = mask.landmass(x, y) else {
                continue;
            };
            let (wx, wy) = view.to_world(x, y);
            let fixed = usize::from(who).checked_sub(1).and_then(|i| ISLETS.get(i));
            let e: Ellipse = match who {
                ISLE => isles.at(wx, wy).map_or(BODY, |i| i.reach),
                _ => *fixed.unwrap_or(&BODY),
            };
            let q =
                (mul(div(wx - e.cx, e.rx), lo) + mul(div(wy - e.cy, e.ry), lo) + lo).clamp(0, ONE);
            let mut col = mix(SNOW, SNOW_SHADE, alpha(mul(q, hi)));
            if mask.is_crag(x, y) {
                col = mix(col, Rgb::new(242, 247, 254), 154);
            }
            // An island's speckle comes from the place itself: drawing it from `rng` would
            // change the speckle of the home island with every island above it.
            let r = match who {
                ISLE => Rng::new(u64::from(hash2(SEED, floor(wx), floor(wy)))).unit(),
                _ => rng.unit(),
            };
            if r < 13 {
                col = shade(col, 236);
            } else if r < 20 {
                col = Rgb::new(246, 250, 255);
            }
            c.blend(x, y, col, 256);
            if !mask.is_land(x, y - 1) && y - 1 > view.hz {
                c.blend(x, y - 1, Rgb::new(170, 192, 220), 115);
            }
        }
    }
}

/// An `Fx` fraction as an alpha.
fn alpha(v: Fx) -> Alpha {
    Alpha::try_from(v.clamp(0, ONE)).unwrap_or(0)
}

/// The crag's rock face under its south edge, and the pale light thrown on the town side.
fn crag_face(c: &mut Canvas, view: &View, mask: &LandMask) {
    let face = view.len(fx(6), 2);
    for y in view.hz + 1..view.bottom - face - 2 {
        for x in 0..view.w {
            if !(mask.is_crag(x, y) && !mask.is_crag(x, y + 1) && mask.is_land(x, y + 2)) {
                continue;
            }
            let (wx, _) = view.to_world(x, y);
            let hgt = (face + round(mul(307, sin(div(wx, fx(4)))))).max(2);
            let base = floor(wx) / 4;
            for i in 1..=hgt {
                let mut col = [
                    Rgb::new(92, 100, 124),
                    Rgb::new(70, 78, 100),
                    Rgb::new(56, 62, 82),
                ][usize::try_from(pat(i + base, 3)).unwrap_or(0)];
                if i == 1 {
                    col = Rgb::new(120, 130, 156);
                } else if pat(floor(wx * 3), 7) == 0 {
                    col = Rgb::new(44, 50, 68);
                }
                c.blend(x, y + i, col, 256);
            }
            c.blend(x, y + hgt + 1, Rgb::new(146, 164, 200), 192);
            c.blend(x, y + hgt + 2, Rgb::new(158, 176, 210), 102);
        }
    }
}

/// The colour of row `i` of a sea cliff `ch` rows high at world x `wx`.
fn cliff_colour(i: i32, ch: i32, wx: Fx) -> Rgb {
    let tones = [
        Rgb::new(66, 72, 90),
        Rgb::new(50, 56, 72),
        Rgb::new(40, 44, 60),
    ];
    let idx = usize::try_from(pat(i + floor(wx).div_euclid(5), 3)).unwrap_or(0);
    let mut col = tones.get(idx).copied().unwrap_or_default();
    if pat(floor(wx) * 7, 11) == 0 {
        col = shade(col, 179);
    }
    if i == 1 {
        Rgb::new(158, 176, 208)
    } else if i == ch && ch > 2 {
        Rgb::new(24, 28, 42)
    } else {
        col
    }
}

/// The shore: a timber quay round the harbour bay, sea cliff everywhere else, each with a
/// frosted waterline.
fn shore_edge(c: &mut Canvas, view: &View, mask: &LandMask) {
    for y in view.hz + 1..view.bottom - 1 {
        for x in 0..view.w {
            if !mask.is_land(x, y) || mask.is_land(x, y + 1) {
                continue;
            }
            let (wx, wy) = view.to_world(x, y);
            let quay = inside(wx, wy + fx(2), &BAY, 0, frac(5, 2));
            let ch = if quay {
                view.len(fx(3), 2)
            } else {
                view.len(fx(6) + mul(410, sin(div(wx, fx(5)))), 2)
            };
            for i in 1..=ch {
                if y + i >= view.bottom {
                    break;
                }
                let col = match (quay, i) {
                    (true, 1) => Rgb::new(156, 120, 80),
                    (true, _) if pat(x, 3) != 0 => Rgb::new(78, 58, 42),
                    (true, _) => Rgb::new(34, 26, 22),
                    _ => cliff_colour(i, ch, wx),
                };
                c.blend(x, y + i, col, 256);
            }
            if y + ch + 1 < view.bottom {
                c.blend(x, y + ch + 1, FROST, if pat(x, 3) != 0 { 179 } else { 77 });
            }
        }
    }
}

/// Footpaths trodden in the snow.
fn paths(c: &mut Canvas, view: &View) {
    let fine = view.s >= 230;
    for pts in PATHS {
        for pair in pts.windows(2) {
            let (Some(a), Some(b)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            let ((xa, ya), (xb, yb)) = (view.to_screen(a.0, a.1), view.to_screen(b.0, b.1));
            c.line((xa, ya), (xb, yb), PATH, 205);
            if fine {
                c.line((xa, ya + 1), (xb, yb + 1), PATH, 90);
            }
        }
    }
}

/// The street lamps, drawn last so no pier plank covers a post.
fn lamps(c: &mut Canvas, view: &View) {
    for &(wx, wy) in &LAMPS {
        let (lx, ly) = view.to_screen(wx, wy);
        let post = view.len(fx(4), 2);
        c.rect((lx, ly - post), (lx, ly - 1), Rgb::new(52, 40, 30), 256);
        c.blend(lx, ly - post - 1, GOLD, 256);
        c.glow((lx, ly - post - 1), AMBER, view.len(fx(5), 3), 115);
    }
}

/// Loose rock sprinkled on the land.
fn loose_rock(c: &mut Canvas, view: &View, mask: &LandMask, rng: &mut Rng) {
    for _ in 0..ROCKS * view.k * view.k {
        let x = rng.range(0, view.w);
        let y = rng.range(view.hz + 1, view.bottom);
        if mask.is_land(x, y) && mask.is_land(x + 2, y + 1) && mask.is_land(x - 1, y - 1) {
            c.blend(x, y, Rgb::new(70, 78, 98), 256);
            if view.s >= 180 {
                c.blend(x + 1, y, Rgb::new(52, 58, 76), 256);
            }
            c.blend(x + 1, y + 1, Rgb::new(150, 168, 204), 179);
        }
    }
}

/// Paints the breakwater, wharves, finger piers and, over them, the street lamps.
pub fn paint_harbour(c: &mut Canvas, view: &View, mask: &LandMask) {
    mole(c, view, mask);
    for &(x0, x1, y) in WHARVES {
        wharf(c, view, mask, (x0, x1, y));
    }
    for (x, y0, y1, w) in PIERS {
        pier(c, view, (x, y0, y1), w);
    }
    lamps(c, view);
}

/// World point `i` of the mole: its first fifth runs south from the west shore, the rest east
/// along the south side of the harbour, so the berths of the harbour row lie along it.
fn mole_point(i: i32) -> (Fx, Fx) {
    let q = frac(i, MOLE_STEPS - 1);
    let bend = ONE / 5;
    if q < bend {
        let t = 5 * q;
        (fx(92) + mul(fx(4), t), fx(98) + mul(fx(33), t))
    } else {
        let t = div(q - bend, ONE - bend);
        (fx(96) + mul(fx(148), t), fx(131))
    }
}

/// The screen pixels of the breakwater's stone: round caps along the mole curve.
pub fn mole_pixels(view: &View, mask: &LandMask) -> BTreeSet<(i32, i32)> {
    let mut set = BTreeSet::new();
    for i in 0..MOLE_STEPS {
        let (wx, wy) = mole_point(i);
        let (px, py) = view.to_screen(wx, wy);
        let rad = view.len(frac(24, 10), 1) + i32::from(i * 7 % 3 == 0);
        if mask.is_land(px, py - 1) {
            continue;
        }
        for dx in -rad..=rad {
            let across = div(fx(dx), fx(rad) + frac(1, 2));
            let arc = sqrt((ONE - mul(across, across)).max(0));
            let top = py - round(mul(mul(fx(rad), 230), arc));
            set.extend((top..=py + 1).map(|row| (px + dx, row)));
        }
    }
    set
}

/// The breakwater: a snow-capped stone mole with a green light on its tip.
fn mole(c: &mut Canvas, view: &View, mask: &LandMask) {
    let set = mole_pixels(view, mask);
    for &(x, y) in &set {
        if !set.contains(&(x, y - 1)) {
            c.blend(x, y, SNOW, 256);
        } else if !set.contains(&(x, y + 1)) {
            c.blend(x, y, Rgb::new(30, 34, 48), 256);
            c.blend(x, y + 1, Rgb::new(190, 208, 232), 102);
        } else if pat(x * 5 + y * 3, 7) != 0 {
            c.blend(x, y, Rgb::new(66, 72, 92), 256);
        } else {
            c.blend(x, y, Rgb::new(46, 50, 68), 256);
        }
    }
    let (gx, gy) = view.to_screen(MOLE_TIP.0, MOLE_TIP.1);
    let top = gy - view.len(fx(5), 2);
    c.rect((gx, top), (gx, gy), Rgb::new(70, 74, 90), 256);
    c.blend(gx, top - 1, Rgb::new(90, 255, 170), 256);
    c.glow(
        (gx, top - 1),
        Rgb::new(40, 220, 130),
        view.len(fx(5), 3),
        128,
    );
}

/// The screen pixels a wharf's capping and deck cover, at world `(west x, east x, y)`: what
/// `wharf` paints above the water, without its posts.
pub fn wharf_pixels(view: &View, (wx0, wx1, wy): (Fx, Fx, Fx)) -> BTreeSet<(i32, i32)> {
    let (xa, y) = view.to_screen(wx0, wy);
    let (xb, _) = view.to_screen(wx1, wy);
    (xa..=xb)
        .flat_map(|x| (y - 1..y + wharf_thick(view)).map(move |row| (x, row)))
        .collect()
}

/// Rows of a wharf's deck: two at the fine zoom, one at the coarse.
fn wharf_thick(view: &View) -> i32 {
    if view.s >= 230 { 2 } else { 1 }
}

/// A timber wharf running east-west at world `(west x, east x, y)`.
fn wharf(c: &mut Canvas, view: &View, mask: &LandMask, (wx0, wx1, wy): (Fx, Fx, Fx)) {
    let (xa, y) = view.to_screen(wx0, wy);
    let (xb, _) = view.to_screen(wx1, wy);
    let thick = wharf_thick(view);
    for x in xa..=xb {
        let cap = if pat(x, 5) != 0 {
            SNOW
        } else {
            Rgb::new(150, 120, 84)
        };
        c.blend(x, y - 1, cap, 256);
        for i in 0..thick {
            let col = match (i, pat(x, 3)) {
                (0, 0) => Rgb::new(104, 78, 54),
                (0, _) => Rgb::new(132, 100, 68),
                _ => Rgb::new(96, 72, 50),
            };
            c.blend(x, y + i, col, 256);
        }
        if mask.is_land(x, y + thick + 1) {
            continue;
        }
        c.blend(x, y + thick, WATER_DARK, 128);
        if pat(x, view.len(fx(6), 4)) == 0 {
            c.rect(
                (x, y + thick),
                (x, y + thick + view.len(fx(3), 1)),
                POST,
                256,
            );
        }
    }
}

/// A pier at world `(x, from y, to y)` running out toward the viewer, `w0` world units wide.
fn pier(c: &mut Canvas, view: &View, (wx, wy0, wy1): (Fx, Fx, Fx), w0: i32) {
    let (x0, ya) = view.to_screen(wx, wy0);
    let (_, yb) = view.to_screen(wx, wy1);
    let pw = view.len(fx(w0), 2);
    let spacing = view.len(fx(5), 3);
    for y in ya..=yb {
        let plank = if pat(y, 2) != 0 {
            Rgb::new(132, 100, 68)
        } else {
            Rgb::new(108, 82, 56)
        };
        for i in 0..pw {
            let col = if i == pw - 1 {
                shade(plank, 184)
            } else if i == 0 && pat(y, 4) != 0 {
                SNOW
            } else {
                plank
            };
            c.blend(x0 + i, y, col, 256);
        }
        c.blend(x0 + pw, y, WATER_DARK, 115);
        if pat(y, spacing) == 0 {
            c.blend(x0 - 1, y, POST, 256);
            c.blend(x0 + pw, y, POST, 256);
        }
    }
}
