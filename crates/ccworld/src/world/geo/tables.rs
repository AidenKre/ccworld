//! Data for `geo`: the world's fixed landmarks, scattered things and house colours, as
//! the art's whole-number world units turned into `Fx` at compile time.
//!
//! Must not know: anything but the numbers.

use ccworld_term::Rgb;

use super::super::fixed::{Fx, fx};
use super::{Ellipse, House};

/// An ellipse from whole-number world units.
const fn ell(cx: i32, cy: i32, rx: i32, ry: i32) -> Ellipse {
    Ellipse {
        cx: fx(cx),
        cy: fx(cy),
        rx: fx(rx),
        ry: fx(ry),
    }
}

/// A colour from its three channels.
const fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

/// A house from whole-number world units.
const fn house(x: i32, y: i32, w: i32, wall: Rgb) -> House {
    House {
        x: fx(x),
        y: fx(y),
        w: fx(w),
        wall,
    }
}

/// `N` (x, y) points from a flat list of whole numbers.
const fn pairs<const N: usize>(raw: &[i32]) -> [(Fx, Fx); N] {
    let mut out = [(0, 0); N];
    let mut i = 0;
    while i < N {
        out[i] = (fx(raw[2 * i]), fx(raw[2 * i + 1]));
        i += 1;
    }
    out
}

/// `N` (x, y, width) triples from a flat list of whole numbers.
const fn triples<const N: usize>(raw: &[i32]) -> [(Fx, Fx, Fx); N] {
    let mut out = [(0, 0, 0); N];
    let mut i = 0;
    while i < N {
        out[i] = (fx(raw[3 * i]), fx(raw[3 * i + 1]), fx(raw[3 * i + 2]));
        i += 1;
    }
    out
}

/// World x the camera is centred on.
pub const CX: Fx = fx(136);
/// World y the camera is centred on.
pub const CY: Fx = fx(86);

/// The main body of the home island.
pub const BODY: Ellipse = ell(136, 86, 80, 30);

/// The point of land reaching east from the home island.
pub const EAST_POINT: Ellipse = ell(204, 74, 24, 11);

/// The harbour bay, which is sea even inside the island.
pub const BAY: Ellipse = ell(130, 118, 30, 11);

/// The crag the lighthouse stands on.
pub const CRAG: Ellipse = ell(138, 74, 34, 10);

/// The small islets round the home island; islet `i` is landmass `i + 1`.
pub const ISLETS: [Ellipse; 4] = [
    ell(322, 80, 22, 9),
    ell(-44, 150, 18, 8),
    ell(364, 140, 26, 10),
    ell(60, -10, 20, 7),
];

/// The lighthouse.
pub const LIGHT: (Fx, Fx) = (fx(138), fx(76));
/// The church.
pub const CHURCH: (Fx, Fx) = (fx(182), fx(93));

/// Skerries as (x, y, width).
pub const SKERRIES: [(Fx, Fx, Fx); 14] = triples(&[
    240, 128, 8, -60, 60, 8, 330, 110, 9, -90, 120, 10, 400, 40, 8, 150, 180, 9, 20, 190, 8, 260,
    196, 10, -30, 10, 7, 200, -8, 8, 48, 122, 8, 236, 70, 6, 124, 170, 7, 300, 172, 8,
]);

/// Drifting ice as (x, y, width).
pub const ICE: [(Fx, Fx, Fx); 18] = triples(&[
    226, 134, 10, 186, 44, 8, 140, 40, 6, 300, 60, 7, 16, 106, 8, -50, 40, 9, 290, 124, 8, -100,
    150, 10, 300, 192, 9, 90, 172, 7, 380, 170, 9, 392, 120, 8, -110, 70, 8, 180, 10, 7, 240, 162,
    8, 190, 152, 8, -20, 70, 7, 30, 10, 7,
]);

/// Pine trees as (x, y).
pub const PINES: [(Fx, Fx); 46] = pairs(&[
    84, 70, 92, 66, 100, 64, 108, 62, 118, 61, 128, 60, 140, 60, 152, 61, 162, 62, 172, 64, 182,
    66, 190, 64, 198, 66, 206, 68, 214, 70, 220, 74, 210, 76, 200, 74, 190, 72, 70, 82, 76, 78, 82,
    84, 64, 86, 112, 70, 120, 68, 160, 69, 168, 72, 126, 66, 178, 76, 106, 78, 98, 82, 172, 82,
    312, 77, 319, 75, 328, 77, 335, 80, 356, 137, 364, 135, 372, 137, 348, 141, 380, 140, 54, -12,
    62, -13, 68, -10, -50, 148, -38, 147,
]);

/// Street lamps as (x, y).
pub const LAMPS: [(Fx, Fx); 9] = pairs(&[
    22, 88, 64, 88, 154, 138, 154, 114, 115, 124, 133, 126, 244, 88, 160, 106, 96, 104,
]);

/// Footpaths, each a list of (x, y) points.
pub const PATHS: [&[(Fx, Fx)]; 4] = [
    &pairs::<7>(&[138, 76, 132, 88, 124, 93, 112, 100, 98, 102, 84, 98, 70, 92]),
    &pairs::<4>(&[132, 88, 146, 93, 158, 100, 170, 104]),
    &pairs::<4>(&[170, 104, 186, 100, 200, 94, 212, 90]),
    &pairs::<2>(&[138, 76, 150, 80]),
];

/// Colour `RED` of the art.
pub const RED: Rgb = rgb(132, 46, 42);

/// Colour `DARK_RED` of the art.
pub const DARK_RED: Rgb = rgb(118, 40, 40);

/// Colour `OCHRE` of the art.
pub const OCHRE: Rgb = rgb(152, 114, 56);

/// Colour `BLUE` of the art.
pub const BLUE: Rgb = rgb(58, 84, 122);

/// Colour `WHITE` of the art.
pub const WHITE: Rgb = rgb(198, 200, 208);

/// Colour `GREEN` of the art.
pub const GREEN: Rgb = rgb(64, 104, 84);

/// Colour `SNOW` of the art.
pub const SNOW: Rgb = rgb(228, 236, 248);

/// Colour `SNOW_SHADE` of the art.
pub const SNOW_SHADE: Rgb = rgb(172, 190, 222);

/// Colour `INK` of the art.
pub const INK: Rgb = rgb(40, 42, 54);

/// Colour `SHADOW` of the art.
pub const SHADOW: Rgb = rgb(120, 140, 178);

/// The houses: position, width and wall colour.
pub const HOUSES: [House; 19] = [
    house(150, 80, 7, WHITE),
    house(98, 98, 8, RED),
    house(110, 96, 7, OCHRE),
    house(121, 98, 8, BLUE),
    house(133, 96, 7, DARK_RED),
    house(144, 98, 8, WHITE),
    house(156, 96, 7, GREEN),
    house(167, 99, 8, RED),
    house(104, 105, 11, DARK_RED),
    house(140, 104, 11, OCHRE),
    house(76, 100, 7, BLUE),
    house(86, 106, 8, OCHRE),
    house(70, 93, 7, RED),
    house(170, 109, 9, DARK_RED),
    house(182, 103, 7, OCHRE),
    house(192, 98, 8, BLUE),
    house(200, 91, 7, RED),
    house(318, 86, 7, RED),
    house(362, 143, 7, OCHRE),
];
