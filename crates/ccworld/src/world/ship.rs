//! One ship, drawn by its `Rig`: a wooden square-rigger seen from above at an angle so the
//! deck shows, at any hull length, with sails, gun ports, a flag and lanterns.
//!
//! Must not know: sessions, files, cells, the sea it floats on.

pub mod flag;
mod rig;
mod slack;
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
    /// Every sail set, with no wind in it: hanging slack from its yard.
    Slack,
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
    /// Where the signal flag runs, whether or not one is flown.
    pub halyard: Halyard,
}

/// The run of a ship's signal flag in sprite pixels: the flag is hoisted from the deck up the
/// foremast to a staff above the masthead, and flies towards the bow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Halyard {
    /// The foremast's column; the cloth's hoist edge is the column on its bow side.
    pub x: i32,
    /// The cloth's top row when the flag is fully hoisted; at least 1, so a fold that lifts
    /// the cloth a pixel stays on the sprite.
    pub top: i32,
    /// The cloth's top row as the hoist begins, the cloth lying just above the deck.
    pub deck: i32,
    /// The foremast's top row, which the staff stands on.
    pub mast_top: i32,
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
        Rig::Ship => &[(20, 44), (47, 66), (74, 54)],
        Rig::Brig => &[(30, 56), (68, 54)],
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
        let rev = self.masts.iter().rev();
        rev.max_by_key(|m| m.base - m.top).unwrap_or(&self.masts[0])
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
            ports.push((x, (c.bottom - 1).min(c.near + 3).max(c.near + 1)));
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

/// The ship of `look.rig` with a hull `len` pixels long (at least 9), its signal flag, if it
/// has one, at the top of its halyard with the cloth at rest.
pub fn ship_sprite(len: i32, look: &ShipLook) -> ShipSprite {
    build(len, look, true)
}

/// `ship_sprite` without the signal flag's cloth and staff, for a caller that flies the flag
/// itself, in motion, on `ShipSprite::halyard`. Everything else is the same picture.
pub fn ship_sprite_unflagged(len: i32, look: &ShipLook) -> ShipSprite {
    build(len, look, false)
}

/// The ship of `look`, with its signal flag drawn when `flown`.
fn build(len: i32, look: &ShipLook, flown: bool) -> ShipSprite {
    let l = len.max(9);
    let d = Dims::new(l, look.rig);
    let mut sp = Sprite::new(d.tw, d.th);
    let ports = hull(&mut sp, &d, look.seed);
    deck_and_ports(&mut sp, &d, &ports, look);
    rig::masts(&mut sp, &d);
    rig::sails(&mut sp, &d, look.sails);
    let mut lanterns = vec![(d.sx, d.far_at(d.sx) - 2)];
    // Last, so no sail or rope hides the lantern.
    sp.put(d.sx, lanterns[0].1 + 1, WOOD);
    sp.put(d.sx, lanterns[0].1, GOLD);
    lanterns.extend(rig::flags(&mut sp, &d, look, flown));
    ShipSprite {
        sprite: sp,
        lanterns,
        len: l,
        halyard: rig::halyard(&d),
    }
}
