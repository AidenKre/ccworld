//! The pictures of a dory: a small boat with a pale sail, a dark mast and a lantern at the
//! bow, in two sizes, each drawn from a hand-made grid.
//!
//! Must not know: where a dory is, which ship it belongs to, how many there are.

use ccworld_term::Rgb;

use super::super::canvas::{Alpha, Canvas};

/// The sail.
const SAIL: Rgb = Rgb::new(246, 232, 196);
/// The shaded foot of the sail.
const SAIL_SHADE: Rgb = Rgb::new(206, 184, 142);
/// The mast and the bow post.
const MAST: Rgb = Rgb::new(84, 58, 38);
/// The top plank, the one the light catches.
const GUNWALE: Rgb = Rgb::new(176, 128, 80);
/// The planks.
const HULL: Rgb = Rgb::new(128, 90, 56);
/// The planks under the water line of the boat.
const KEEL: Rgb = Rgb::new(92, 64, 42);
/// The lantern.
const LANTERN: Rgb = Rgb::new(255, 190, 80);
/// The lantern's flame, brighter than anything else a boat has.
const FLAME: Rgb = Rgb::new(255, 240, 176);
/// Lantern light spilled on the water.
const AMBER: Rgb = Rgb::new(255, 196, 92);
/// Shadow under the hull.
const SHADOW: Rgb = Rgb::new(2, 6, 16);
/// Foam off the stern.
const FOAM: Rgb = Rgb::new(210, 206, 190);

/// A boat of one size: its rows from the top of the sail down, bow to the right. `M` mast,
/// `S` sail, `o` its edge, `T` the shaded foot of it, `F` flame, `L` lantern, `P` top plank, `H` planks, `K`
/// the lower planks, `x` shadow, `f` foam, a dot nothing.
struct Boat {
    /// The rows of the picture.
    rows: &'static [&'static str],
    /// The row of the top plank: the row a boat's place is given at.
    gunwale: i32,
    /// How far the lantern's glow reaches, in pixels.
    glow: i32,
}

impl Boat {
    /// How many pixels long the boat is.
    fn length(&self) -> i32 {
        i32::try_from(self.rows.first().map_or(0, |r| r.len())).unwrap_or(0)
    }
}

/// The boat at the coarse zoom: 7 pixels long, 7 high.
const SMALL: Boat = Boat {
    rows: &[
        "....M..", //
        "...SM..", "..SSM..", ".SSSM.F", "PPPPPPP", "fHHHHH.", ".xxxxx.",
    ],
    gunwale: 4,
    glow: 3,
};

/// The boat at the fine zoom: 13 pixels long, 11 high.
const LARGE: Boat = Boat {
    rows: &[
        "........M....",
        "......oSM....",
        ".....oSSM....",
        "....oSSSM...F",
        "...oSSSSM...L",
        "..oSSSSSM...M",
        ".oTTTTTTM...M",
        "PPPPPPPPPPPPP",
        "ffHHHHHHHHHH.",
        "..KKKKKKKKK..",
        "..xxxxxxxxx..",
    ],
    gunwale: 7,
    glow: 5,
};

/// The boat drawn at `size` pixels long: the fine one for 13 and over, else the coarse one.
fn boat(size: i32) -> &'static Boat {
    if size >= 13 { &LARGE } else { &SMALL }
}

/// What a character of a boat's picture paints: a colour and how much of it.
fn ink(ch: char) -> Option<(Rgb, Alpha)> {
    match ch {
        'M' => Some((MAST, 256)),
        'S' => Some((SAIL, 256)),
        'T' => Some((SAIL_SHADE, 256)),
        'o' => Some((MAST, 150)),
        'F' => Some((FLAME, 256)),
        'L' => Some((LANTERN, 256)),
        'P' => Some((GUNWALE, 256)),
        'H' => Some((HULL, 256)),
        'K' => Some((KEEL, 256)),
        'x' => Some((SHADOW, 77)),
        'f' => Some((FOAM, 128)),
        _ => None,
    }
}

/// The box of the boat drawn at `size` with its top plank at row `y` and its left edge at `x`,
/// as inclusive (left, top, right, bottom) pixels.
pub(super) fn bounds((x, y): (i32, i32), size: i32) -> (i32, i32, i32, i32) {
    let b = boat(size);
    let high = i32::try_from(b.rows.len()).unwrap_or(0);
    (
        x,
        y - b.gunwale,
        x + b.length() - 1,
        y - b.gunwale + high - 1,
    )
}

/// How far a boat's glow reaches past its lantern, in pixels.
pub(super) fn glow_reach(size: i32) -> i32 {
    boat(size).glow
}

/// Draws the boat with its top plank at row `y` and its left edge at `x`, its bow to the right
/// when `facing_right`. The glow goes under the boat, so it lights the water and not the sail.
pub(super) fn paint(c: &mut Canvas, (x, y): (i32, i32), facing_right: bool, size: i32) {
    let b = boat(size);
    let top = y - b.gunwale;
    let wide = b.length();
    let column = |col: i32| {
        if facing_right {
            x + col
        } else {
            x + wide - 1 - col
        }
    };
    let mut lamp = None;
    for (row, line) in (0..).zip(b.rows) {
        for (col, ch) in (0..).zip(line.chars()) {
            if ch == 'F' {
                lamp = Some((column(col), top + row));
            }
        }
    }
    if let Some(at) = lamp {
        c.glow(at, AMBER, b.glow, 128);
    }
    for (row, line) in (0..).zip(b.rows) {
        for (col, ch) in (0..).zip(line.chars()) {
            if let Some((rgb, a)) = ink(ch) {
                c.blend(column(col), top + row, rgb, a);
            }
        }
    }
}
