//! How one snowy owl is painted: white feathers with cool grey shading, a faint soft edge
//! round the outside of the bird so that it shows on snow, and the orange lantern that hangs
//! under it with a little light round it. One letter of a grid is one picture pixel.
//!
//! Must not know: where an owl is, which subagent it is, how many there are, what is in front
//! of it (the caller says which pixels are hidden).

use ccworld_term::Rgb;

use super::grids::{FLYING, Grid, PERCHED, SPREAD};
use super::look::{Heading, Look, WINGS};
use crate::world::canvas::{Alpha, Canvas};

/// Feathers in the light.
const WHITE: Rgb = Rgb::new(246, 248, 252);
/// Feathers turned from the light: the far wing, the flank.
const SOFT: Rgb = Rgb::new(214, 222, 238);
/// The shaded underside and the bars across the wings.
const GREY: Rgb = Rgb::new(156, 170, 198);
/// The dark flecks at the wing tips and the tail.
const SLATE: Rgb = Rgb::new(112, 122, 146);
/// The eyes.
const EYE: Rgb = Rgb::new(34, 30, 30);
/// The edge round the bird: a slate blue that the night sea all but swallows.
const EDGE: Rgb = Rgb::new(34, 52, 88);
/// How much of the edge is laid under and beside the bird, out of 256.
const EDGE_UNDER: Alpha = 184;
/// The edge over the bird, where the light falls: fainter.
const EDGE_OVER: Alpha = 136;
/// What the lantern hangs by.
const HANDLE: Rgb = Rgb::new(104, 66, 36);
/// The top of the lantern's flame.
pub const FLAME_LIGHT: Rgb = Rgb::new(255, 188, 76);
/// The lantern's flame: orange, well clear of the lamps' yellow and the snow's cream.
pub const FLAME: Rgb = Rgb::new(255, 132, 24);
/// The light the lantern spills round it.
const GLOW: Rgb = Rgb::new(255, 140, 36);
/// The light beside the lantern, out of 256, and one pixel further out.
const GLOW_NEAR: Alpha = 78;
/// See `GLOW_NEAR`.
const GLOW_FAR: Alpha = 30;

/// The grid of `look`, and whether it is drawn mirrored.
fn grid(look: Look) -> (Grid, bool) {
    match look {
        Look::Flying(heading, wings) => {
            let (h, mirror) = match heading {
                Heading::E => (0, false),
                Heading::NE => (1, false),
                Heading::N => (2, false),
                Heading::SE => (3, false),
                Heading::S => (4, false),
                Heading::W => (0, true),
                Heading::NW => (1, true),
                Heading::SW => (3, true),
            };
            let p = WINGS.iter().position(|&w| w == wings).unwrap_or(1);
            (FLYING[h][p], mirror)
        }
        Look::Perched => (PERCHED, false),
        Look::Spread => (SPREAD, false),
    }
}

/// The colour of a grid letter, or `None` for an empty pixel. `A` marks the pixel the
/// lantern hangs under and is drawn as shaded feather.
fn ink(ch: char) -> Option<Rgb> {
    match ch {
        'W' => Some(WHITE),
        'w' | 'A' => Some(SOFT),
        'g' => Some(GREY),
        'd' => Some(SLATE),
        'y' => Some(EYE),
        _ => None,
    }
}

/// The feathers of `look` as (column, row, colour), counted from the pixel the lantern hangs
/// under; rows grow downwards.
pub fn feathers(look: Look) -> Vec<(i32, i32, Rgb)> {
    let (rows, mirror) = grid(look);
    let width = i32::try_from(rows.first().map_or(0, |r| r.len())).unwrap_or(0);
    let mut anchor = (0, 0);
    let mut out = Vec::new();
    for (y, row) in (0..).zip(rows) {
        for (x, ch) in (0..).zip(row.chars()) {
            let col = if mirror { width - 1 - x } else { x };
            if ch == 'A' {
                anchor = (col, y);
            }
            if let Some(rgb) = ink(ch) {
                out.push((col, y, rgb));
            }
        }
    }
    for p in &mut out {
        p.0 -= anchor.0;
        p.1 -= anchor.1;
    }
    out
}

/// The lantern's pixels as (column, row, colour) from the pixel it hangs under.
const LANTERN: [(i32, i32, Rgb); 5] = [
    (0, 1, HANDLE),
    (0, 2, FLAME_LIGHT),
    (1, 2, FLAME_LIGHT),
    (0, 3, FLAME),
    (1, 3, FLAME),
];

/// Draws the bird with its anchor at `at` and its lantern under it, leaving every pixel
/// `hidden` says is covered.
pub fn paint(c: &mut Canvas, at: (i32, i32), look: Look, hidden: &dyn Fn(i32, i32) -> bool) {
    let body: Vec<(i32, i32, Rgb)> = feathers(look)
        .into_iter()
        .map(|(x, y, rgb)| (at.0 + x, at.1 + y, rgb))
        .collect();
    let lantern = LANTERN.map(|(x, y, rgb)| (at.0 + x, at.1 + y, rgb));
    let drawn = |x: i32, y: i32| body.iter().chain(&lantern).any(|p| (p.0, p.1) == (x, y));
    let mut lay = |x: i32, y: i32, rgb: Rgb, a: Alpha| {
        if !hidden(x, y) {
            c.blend(x, y, rgb, a);
        }
    };
    // The lantern's light: round the flame's four pixels, fading over two.
    let (left, top) = (at.0, at.1 + 2);
    for y in top - 2..top + 4 {
        for x in left - 2..left + 4 {
            let past = (left - x).max(x - left - 1).max(0) + (top - y).max(y - top - 1).max(0);
            let a = match past {
                1 => GLOW_NEAR,
                2 => GLOW_FAR,
                _ => continue,
            };
            if !drawn(x, y) {
                lay(x, y, GLOW, a);
            }
        }
    }
    // Round the outside of the bird only, each pixel once, so that no line crosses it.
    let mut edge: Vec<(i32, i32, Alpha)> = Vec::new();
    for &(x, y, _) in &body {
        for (dx, dy, a) in [
            (0, 1, EDGE_UNDER),
            (-1, 0, EDGE_UNDER),
            (1, 0, EDGE_UNDER),
            (0, -1, EDGE_OVER),
        ] {
            let (ex, ey) = (x + dx, y + dy);
            if drawn(ex, ey) {
                continue;
            }
            match edge.iter_mut().find(|e| (e.0, e.1) == (ex, ey)) {
                Some(e) => e.2 = e.2.max(a),
                None => edge.push((ex, ey, a)),
            }
        }
    }
    for (x, y, a) in edge {
        lay(x, y, EDGE, a);
    }
    for &(x, y, rgb) in body.iter().chain(&lantern) {
        lay(x, y, rgb, 256);
    }
}
