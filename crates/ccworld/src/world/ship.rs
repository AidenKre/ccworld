//! One ship, drawn by its `Rig`: a wooden square-rigger seen from above at an angle so the
//! deck shows, at any hull length, with sails, gun ports, a flag and lanterns.
//!
//! Must not know: sessions, files, cells, the sea it floats on.

#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

use super::canvas::{mix, shade};
use super::fixed::{Fx, ONE, div, fx, mul, pow_unit, round, sin};
use super::rng::Rng;
use super::sprite::Sprite;

/// The three vessel types, largest to smallest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rig {
    /// Three masts, the largest model.
    Ship,
    /// Two masts.
    Brig,
    /// One mast, the smallest model.
    Sloop,
}

/// How much canvas a ship carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sails {
    /// Every sail set.
    Set,
    /// The top sail of each mast set.
    Half,
    /// Every sail furled to its yard.
    Furled,
}

/// What a ship's picture shows beyond its rig.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShipLook {
    /// The vessel type.
    pub rig: Rig,
    /// The sail state.
    pub sails: Sails,
    /// Share of gun ports lit, 0..=256, stern first.
    pub ports_lit: u16,
    /// Lit ports are red instead of amber.
    pub ports_red: bool,
    /// A signal flag on the foremast.
    pub flag: Option<Rgb>,
    /// A lantern at the top of the tallest mast.
    pub masthead: Option<Rgb>,
    /// Seeds the snow lying on the deck.
    pub seed: u64,
}

/// A drawn ship and where its lanterns glow.
pub struct ShipSprite {
    /// The picture; stern at the left, bottom row the near-side waterline.
    pub sprite: Sprite,
    /// Lantern points in sprite pixels: the stern lantern, then the masthead one if lit.
    pub lanterns: Vec<(i32, i32)>,
    /// The hull length used, in pixels.
    pub len: i32,
}

/// Flag colour of a blocked ship.
pub const FLAG_BLOCKED: Rgb = Rgb::new(255, 214, 60);
/// Flag colour of a ship in error.
pub const FLAG_ERROR: Rgb = Rgb::new(220, 40, 40);
/// Masthead lantern colour of a finished ship.
pub const LANTERN_DONE: Rgb = Rgb::new(255, 214, 110);

/// A lit gun port.
const AMBER: Rgb = Rgb::new(255, 196, 92);
/// A lit gun port near the context limit.
const PORT_RED: Rgb = Rgb::new(230, 60, 50);
/// A dark gun port.
const PORT_OFF: Rgb = Rgb::new(26, 16, 12);
/// The stern window: warm, but never the colour of a port, so ports can be counted.
const WINDOW: Rgb = Rgb::new(236, 170, 80);
/// The stern lantern.
const GOLD: Rgb = Rgb::new(255, 214, 110);
/// Snow on decks and yards.
const SNOW: Rgb = Rgb::new(228, 236, 248);
/// Hull planking.
const HULL: Rgb = Rgb::new(92, 56, 40);
/// Deck planking.
const DECK: Rgb = Rgb::new(160, 122, 84);
/// Sailcloth.
const CANVAS: Rgb = Rgb::new(208, 210, 214);
/// Masthead pennant.
const PENNANT: Rgb = Rgb::new(196, 52, 52);
/// Masts, yards and the bowsprit.
const WOOD: Rgb = Rgb::new(58, 40, 30);
/// Rigging, pre-mixed because sprites have no alpha.
const ROPE: Rgb = Rgb::new(88, 80, 78);
/// Cannon breeches on the deck.
const GUN: Rgb = Rgb::new(40, 28, 22);
/// The wale strake along the hull.
const WALE: Rgb = Rgb::new(176, 132, 72);

/// Masts as (position along the hull, height) in percent of the hull length.
const fn masts_of(rig: Rig) -> &'static [(i32, i32)] {
    match rig {
        Rig::Ship => &[(20, 46), (47, 62), (74, 54)],
        Rig::Brig => &[(30, 58), (68, 52)],
        Rig::Sloop => &[(50, 62)],
    }
}

/// The hull length of a rig in world units: 34, 28 or 22.
pub fn hull_len(rig: Rig) -> Fx {
    fx(match rig {
        Rig::Ship => 34,
        Rig::Brig => 28,
        Rig::Sloop => 22,
    })
}

/// `v * p / 100` rounded half up.
fn pct(v: i32, p: i32) -> i32 {
    (v * p + 50).div_euclid(100)
}

/// A percentage as `Fx`.
fn pct_fx(p: i32) -> Fx {
    (p * ONE + 50) / 100
}

/// A pixel position as a polygon corner (the corner is the pixel's centre).
fn pt(x: i32, y: i32) -> (Fx, Fx) {
    (fx(x), fx(y))
}

/// How far the hull's ends rise above the middle, at `u` along it (0..=ONE).
fn lift(l: i32, u: Fx) -> i32 {
    if l < 18 {
        return 0;
    }
    let d = 2 * u - ONE;
    round(mul(333, mul(d, d)))
}

/// One mast.
struct Mast {
    x: i32,
    base: i32,
    top: i32,
}

/// Measures every drawing function shares.
struct Dims {
    l: i32,
    tw: i32,
    th: i32,
    dw: i32,
    sx: i32,
    cy: i32,
    rig: Rig,
    far: Vec<i32>,
    masts: Vec<Mast>,
    tip: (i32, i32),
}

/// One hull column.
struct Col {
    far: i32,
    near: i32,
    bottom: i32,
    u: Fx,
}

impl Dims {
    /// The measures of a hull `l` long.
    fn new(l: i32, rig: Rig) -> Dims {
        let dw = ((l * 85 + 500) / 1000).max(1);
        let side = pct(l, 9).max(1);
        let hm = pct(l, masts_of(rig).iter().map(|m| m.1).max().unwrap_or(0));
        let sx = 3;
        let th = hm + dw + side + 8;
        let mut d = Dims {
            l,
            tw: sx + l + pct(l, 20) + 3,
            th,
            dw,
            sx,
            cy: th - 2 - side - dw,
            rig,
            far: Vec::new(),
            masts: Vec::new(),
            tip: (0, 0),
        };
        d.far = (0..l).map(|i| d.col(i).far).collect();
        d.masts = masts_of(rig)
            .iter()
            .map(|&(at, h)| {
                let base = d.cy - lift(l, pct_fx(at));
                Mast {
                    x: sx + pct(l, at),
                    base,
                    top: base - pct(l, h),
                }
            })
            .collect();
        d.tip = (sx + l + pct(l, 18), d.cy - lift(l, ONE) - 1 - pct(l, 7));
        d
    }

    /// Hull column `i`, counted from the stern.
    fn col(&self, i: i32) -> Col {
        let u = div(fx(i), fx(self.l - 1));
        let shape = if u < 192 {
            205 + mul(51, sin(mul(u, 1072)))
        } else {
            mul(205, pow_unit(((ONE - u) * 4).min(ONE), 141))
        };
        let w = round(mul(fx(self.dw), shape));
        let centre = self.cy - lift(self.l, u);
        let stern_cut = i32::from(u < 13);
        let bow_cut = round(mul(fx(2), ((u - 230) * 10).max(0)));
        Col {
            far: centre - w,
            near: centre + w,
            bottom: self.th - 1 - stern_cut - bow_cut,
            u,
        }
    }

    /// The far deck edge at sprite column `x`.
    fn far_at(&self, x: i32) -> i32 {
        usize::try_from(x - self.sx)
            .ok()
            .and_then(|i| self.far.get(i))
            .copied()
            .unwrap_or(self.cy)
    }

    /// The tallest mast, first on a tie.
    fn tallest(&self) -> &Mast {
        let mut best = &self.masts[0];
        for m in &self.masts {
            if m.base - m.top > best.base - best.top {
                best = m;
            }
        }
        best
    }
}

/// The hull, its deck and the snow on it. Returns the columns of the gun ports, stern first.
fn hull(sp: &mut Sprite, d: &Dims, seed: u64) -> Vec<(i32, i32)> {
    let mut rng = Rng::new(seed);
    let mut ports = Vec::new();
    for i in 0..d.l {
        let x = d.sx + i;
        let c = d.col(i);
        let castle = c.u < 56;
        for y in c.far..=c.near {
            let mut col = shade(DECK, if castle { 292 } else { ONE });
            if i % 3 == 0 {
                col = shade(col, 230);
            }
            if rng.unit() < 77 {
                col = mix(col, SNOW, 218);
            }
            sp.put(x, y, col);
        }
        sp.put(x, c.far, shade(HULL, 307));
        sp.put(x, c.near, shade(HULL, 384));
        for y in c.near + 1..=c.bottom {
            sp.put(
                x,
                y,
                if y == c.bottom {
                    shade(HULL, 154)
                } else {
                    HULL
                },
            );
        }
        if c.near + 2 < c.bottom {
            sp.put(x, c.near + 2, WALE);
        }
        if c.u > 31 && c.u < 220 && i % 3 == 1 && c.near < c.bottom {
            let y = (c.bottom - 1).min(c.near + 3).max(c.near + 1);
            ports.push((x, y.min(c.bottom)));
        }
        // The quarterdeck step: the column nearest 22% along the hull.
        if d.l >= 18 && (100 * i - 22 * (d.l - 1)).abs() * 2 * d.l < 100 * (d.l - 1) {
            for y in c.far + 1..c.near {
                sp.put(x, y, shade(DECK, 159));
            }
        }
    }
    ports
}

/// The gun ports, lit stern first, the cannon on deck and the stern window.
fn deck_and_ports(sp: &mut Sprite, d: &Dims, ports: &[(i32, i32)], look: &ShipLook) {
    let n = i32::try_from(ports.len()).unwrap_or(0);
    let lit = (i32::from(look.ports_lit.min(256)) * n + 128) >> 8;
    let on = if look.ports_red { PORT_RED } else { AMBER };
    for (k, &(x, y)) in (0..).zip(ports) {
        sp.put(x, y, if k < lit { on } else { PORT_OFF });
    }
    if d.l >= 18 {
        for p in [36, 60] {
            let x = d.sx + pct(d.l, p);
            let y = d.cy - lift(d.l, pct_fx(p));
            sp.put(x, y, GUN);
            sp.put(x + 1, y, GUN);
        }
        let y = d.cy - lift(d.l, 0);
        sp.put(d.sx, y, WINDOW);
        sp.put(d.sx, y + 1, WINDOW);
    }
}

/// The masts, the bowsprit and the rigging between them.
fn masts(sp: &mut Sprite, d: &Dims) {
    let (bx, by) = (d.sx + d.l - 1, d.cy - lift(d.l, ONE));
    sp.line((bx, by), d.tip, WOOD);
    let tall = d.tallest();
    if d.l >= 18 {
        sp.line((tall.x, tall.top), d.tip, ROPE);
        sp.line((tall.x, tall.top), (d.sx, d.far_at(d.sx)), ROPE);
    }
    for m in &d.masts {
        sp.line((m.x, m.base), (m.x, m.top), WOOD);
    }
}

/// One square sail: a trapezoid `half` wide at the top, one wider at the foot, belly to the bow.
fn sail(sp: &mut Sprite, d: &Dims, (mx, yt, yb): (i32, i32, i32), half: i32, tone: Fx) {
    let bulge = if d.l >= 18 { pct(d.l, 3).max(1) } else { 0 };
    let den = (yb - yt).max(1);
    for y in yt..=yb {
        let k = y - yt;
        let reach = half + i32::from(2 * k >= den);
        let belly = (bulge * 8 * k * (den - k) + den * den) / (2 * den * den);
        let x0 = mx - reach + belly;
        let span = (2 * reach).max(1);
        for x in x0..=mx + reach + belly {
            let mut shine = if d.l >= 30 {
                let along = div(x - x0, span);
                let arg = (mul(along, 159) + 31).min(ONE);
                let wave = pow_unit(sin(mul(arg, 804)), 384);
                let lit = 169 + mul(107, wave);
                if (x - mx).rem_euclid(4) == 0 {
                    mul(lit, 241)
                } else {
                    lit
                }
            } else if 4 * (x - x0) < span {
                195
            } else if 100 * (x - x0) > 85 * span {
                269
            } else {
                ONE
            };
            if y == yb && yb > yt {
                shine = mul(shine, 205);
            }
            sp.put(x, y, shade(CANVAS, mul(shine, tone)));
        }
    }
}

/// Yards, square sails, the spanker on the mizzen and the jib.
fn sails(sp: &mut Sprite, d: &Dims, state: Sails) {
    let ship = d.rig == Rig::Ship;
    for (i, m) in d.masts.iter().enumerate() {
        let hgt = m.base - m.top;
        let three = hgt >= 18;
        let (props, widths): (&[i32], &[i32]) = if three {
            (&[25, 33, 42], &[20, 27, 34])
        } else {
            (&[42, 58], &[24, 34])
        };
        let tone = if d.masts.len() > 1 {
            [220, 256, 238][i % 3]
        } else {
            ONE
        };
        let mut y = m.top + if hgt >= 10 { 2 } else { 1 };
        let zone = d.far_at(m.x) - 2 - y;
        let mizzen = ship && i == 0;
        for (k, (&p, &w)) in props.iter().zip(widths).enumerate() {
            let sh = pct(zone, p).max(2);
            let half = pct(hgt, w).max(1);
            let skipped = mizzen && k + 1 == props.len();
            let want = !skipped && (state == Sails::Set || (state == Sails::Half && k == 0));
            sp.line((m.x - half - 1, y), (m.x + half + 1, y), WOOD);
            for x in m.x - half - 1..m.x + half + 2 {
                if x.rem_euclid(4) != 0 {
                    sp.put(x, y - 1, SNOW);
                }
            }
            if want {
                sail(sp, d, (m.x, y + 1, y + sh - 1), half, tone);
            } else if !skipped {
                sp.line((m.x - half, y + 1), (m.x + half, y + 1), shade(CANVAS, 225));
            }
            y += sh + 1;
        }
        if mizzen && state != Sails::Furled {
            let y1 = m.base - pct(hgt, 55);
            let y2 = d.far_at(m.x) - 2;
            let w = pct(d.l, 15);
            let quad = [
                pt(m.x - 1, y1),
                pt(m.x - w, y1 + 2),
                pt(m.x - w - 1, y2),
                pt(m.x - 1, y2),
            ];
            sp.polygon(&quad, shade(CANVAS, 215));
        }
    }
    if state != Sails::Furled {
        jib(sp, d);
    }
}

/// The triangular sail between the foremast and the bowsprit.
fn jib(sp: &mut Sprite, d: &Dims) {
    let Some(m) = d.masts.last() else { return };
    let fh = m.base - m.top;
    let (tx, ty) = d.tip;
    let tri = [
        pt(m.x + 2, m.top + pct(fh, 15)),
        pt(tx - 1, ty),
        pt(m.x + 2, m.base - pct(fh, 40)),
    ];
    sp.polygon(&tri, shade(CANVAS, 230));
    if d.l >= 18 {
        sp.line(
            (m.x + 2, m.top + pct(fh, 36)),
            (tx - 1, ty),
            shade(CANVAS, 159),
        );
    }
}

/// The pennant, the signal flag and the masthead lantern; returns the lantern's point.
fn flags(sp: &mut Sprite, d: &Dims, look: &ShipLook) -> Option<(i32, i32)> {
    let tall = d.tallest();
    for k in 1..(d.l / 7).max(3) {
        sp.put(tall.x + k, tall.top + (k / 2) % 2, PENNANT);
    }
    if let (Some(c), Some(fore)) = (look.flag, d.masts.last()) {
        let (fw, fh) = if d.l >= 26 {
            (5, 4)
        } else if d.l >= 18 {
            (4, 3)
        } else {
            (3, 2)
        };
        for yy in 0..fh {
            for xx in 1..=fw {
                sp.put(fore.x + xx, fore.top + yy, c);
            }
        }
    }
    let c = look.masthead?;
    sp.put(tall.x, tall.top - 1, c);
    Some((tall.x, tall.top - 1))
}

/// The ship of `look.rig` with a hull `len` pixels long (at least 9).
pub fn ship_sprite(len: i32, look: &ShipLook) -> ShipSprite {
    let l = len.max(9);
    let d = Dims::new(l, look.rig);
    let mut sp = Sprite::new(d.tw, d.th);
    let ports = hull(&mut sp, &d, look.seed);
    deck_and_ports(&mut sp, &d, &ports, look);
    masts(&mut sp, &d);
    sails(&mut sp, &d, look.sails);
    let mut lanterns = vec![(d.sx, d.far_at(d.sx) - 2)];
    // Last, so no sail or rope hides the lantern.
    sp.put(d.sx, lanterns[0].1 + 1, WOOD);
    sp.put(d.sx, lanterns[0].1, GOLD);
    lanterns.extend(flags(&mut sp, &d, look));
    ShipSprite {
        sprite: sp,
        lanterns,
        len: l,
    }
}
