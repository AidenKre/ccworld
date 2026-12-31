//! How the frost fair is painted: a striped tent with a lantern on a post beside it, and a
//! skater. One letter of a grid is one picture pixel. A tent is painted into cells of two by
//! four pixels that can show two colours each, so its stripes are two pixels wide and its rows
//! come in fours.
//!
//! Must not know: where a tent stands, where a skater goes, when.

use ccworld_term::Rgb;

use crate::world::canvas::{Alpha, Canvas, shade};

#[cfg(test)]
mod tests;

/// The cloth of a tent's coloured stripes, by the number of its place round the oval: mulled
/// red, dusk blue, pine green and blue again, so that the tents across from each other are
/// alike. All are dark enough to stand out from the ice.
const CLOTHS: [Rgb; 4] = [
    Rgb::new(176, 46, 48),
    Rgb::new(50, 82, 150),
    Rgb::new(38, 110, 84),
    Rgb::new(50, 82, 150),
];
/// The stripes between them.
const CREAM: Rgb = Rgb::new(244, 224, 184);
/// The light in the doorway.
const DOOR: Rgb = Rgb::new(255, 176, 72);
/// The lantern's flame.
const LANTERN: Rgb = Rgb::new(255, 160, 48);
/// The lantern's post.
const POST: Rgb = Rgb::new(78, 54, 44);
/// How dark the edge of the roof is beside its cloth, out of 256.
const EAVES: Alpha = 176;
/// How strongly the lantern and the doorway light the ice before the tent, out of 256.
const POOL: Alpha = 84;

/// A tent: `r` its cloth and `c` the cream, `R` and `C` the same in the shadow of the eaves,
/// `d` the doorway, `L` the lantern and `p` its post; `*` is lit ice.
const TENT: [&str; 18] = [
    "......rr........", //
    "......rr........", //
    "......r.........", //
    "......r.........", //
    "......cc........", //
    ".....rccr.......", //
    "....rrccrr......", //
    "...crrccrrc.....", //
    "..ccrrccrrcc....", //
    "rrccrrccrrccrrLL", //
    "rrccrrccrrccrrLL", //
    "RRCCRRCCRRCCRRLL", //
    "rrccrrddrrccrr.p", //
    "rrccrrddrrccrr.p", //
    "rrccrrddrrccrr.p", //
    "rrccrrddrrccrr.p", //
    "..************..", //
    "....********....",
];

/// The pixels a tent takes from its top left: across and down, its lit ice included.
pub const TENT_SIZE: (i32, i32) = (16, 18);

/// A lantern on the ice, `L` its light and `*` lit ice, stronger beneath it.
const FLAME: [&str; 4] = [
    ".--.", //
    ".LL.", //
    "-LL-", //
    ".**.",
];
/// How strongly the ice beside a lantern is lit, out of 256.
const GLOW: Alpha = 56;
/// How far a lantern and its light reach from where it stands: left, up, right and down.
pub const LIGHT: (i32, i32, i32, i32) = (1, 2, 2, 1);

/// Paints a lantern that stands at `at`.
pub fn paint_light(c: &mut Canvas, at: (i32, i32)) {
    for (y, row) in (at.1 - LIGHT.1..).zip(FLAME) {
        for (x, letter) in (at.0 - LIGHT.0..).zip(row.chars()) {
            match letter {
                'L' => c.set(x, y, LANTERN),
                '*' => c.blend(x, y, DOOR, POOL),
                '-' => c.blend(x, y, DOOR, GLOW),
                _ => {}
            }
        }
    }
}

/// Paints tent `number` with its top left at `at`.
pub fn paint_tent(c: &mut Canvas, at: (i32, i32), number: usize) {
    let cloth = CLOTHS[number % CLOTHS.len()];
    for (y, row) in (at.1..).zip(TENT) {
        for (x, letter) in (at.0..).zip(row.chars()) {
            let (colour, alpha) = match letter {
                'r' => (cloth, 256),
                'c' => (CREAM, 256),
                'R' => (shade(cloth, i32::from(EAVES)), 256),
                'C' => (shade(CREAM, i32::from(EAVES)), 256),
                'd' => (DOOR, 256),
                'L' => (LANTERN, 256),
                'p' => (POST, 256),
                '*' => (DOOR, POOL),
                _ => continue,
            };
            c.blend(x, y, colour, alpha);
        }
    }
}

/// How a skater looks at one moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// Which skater it is, which says the colour of the coat.
    pub who: usize,
    /// Faces right.
    pub right: bool,
    /// One leg is stretched out behind: every other stroke.
    pub stroke: bool,
}

/// The coats, one for each skater.
const COATS: [Rgb; 6] = [
    Rgb::new(168, 40, 52),
    Rgb::new(32, 96, 78),
    Rgb::new(44, 62, 128),
    Rgb::new(142, 84, 30),
    Rgb::new(110, 46, 104),
    Rgb::new(28, 90, 116),
];
/// The scarf that flies behind.
const SCARF: Rgb = Rgb::new(236, 176, 72);
/// The face.
const FACE: Rgb = Rgb::new(232, 190, 160);
/// The hat and the legs.
const DARK: Rgb = Rgb::new(40, 42, 62);

/// A skater facing right with both feet on the ice; the feet stand on the last row and the
/// middle is the column [`MIDDLE`].
const GLIDING: [&str; 6] = [
    "..kk..", //
    "..kF..", //
    "ssoo..", //
    "..ooo.", //
    "..kk..", //
    "..k.k.",
];
/// The same skater pushing off.
const PUSHING: [&str; 6] = [
    "...kk.", //
    "...kF.", //
    ".ssoo.", //
    "..oooo", //
    "..kk..", //
    "kk..k.",
];
/// The column of a skater's middle in the grids.
const MIDDLE: i32 = 3;
/// How far a skater reaches from the feet: left, up, right and down.
pub const REACH: (i32, i32, i32, i32) = (3, 5, 3, 0);

/// Paints a skater whose feet stand at `at`.
pub fn paint_skater(c: &mut Canvas, at: (i32, i32), look: Look) {
    let rows = if look.stroke { &PUSHING } else { &GLIDING };
    for (y, row) in (at.1 + 1 - 6..).zip(rows) {
        for (x, letter) in (-MIDDLE..).zip(row.chars()) {
            let colour = match letter {
                'o' => COATS[look.who % COATS.len()],
                's' => SCARF,
                'F' => FACE,
                'k' => DARK,
                _ => continue,
            };
            let x = if look.right { x } else { -x };
            c.set(at.0 + x, y, colour);
        }
    }
}
