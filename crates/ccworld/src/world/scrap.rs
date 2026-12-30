//! A torn scrap of fishing net with cork floats, trailed at a ship's stern. Ships whose corks
//! have one colour belong together.
//!
//! Must not know: sessions, why a ship trails a net, files, cells.

use ccworld_term::Rgb;

use super::canvas::{Canvas, shade};

#[cfg(test)]
mod tests;

/// The dyes of the corks, in the order they are given out: none is the colour of a flag, a flame,
/// a lantern or the selection. The last is near the edge of a cold ship's ice, so it goes last.
pub const DYES: [Rgb; 4] = [
    Rgb::new(255, 104, 178),
    Rgb::new(150, 232, 84),
    Rgb::new(170, 126, 255),
    Rgb::new(74, 214, 240),
];
/// Undyed cork, for a net past the last dye.
pub const UNDYED: Rgb = Rgb::new(236, 212, 168);
/// The net's twine: pale enough for dark water, and no colour of its own.
const TWINE: Rgb = Rgb::new(134, 136, 122);
/// How much of its colour the wet underside of a cork has left, of 256.
const WET: i32 = 150;

/// The scrap for a ship facing right: `o` is a cork, `u` its wet underside and `x` twine. From
/// column [`STERN`] on it lies behind the hull or under it. The gray dock leaves three pixels from a hull to the bow behind it, so only twine
/// goes farther out, and only at the water, where a bow has risen clear. The corner of
/// the selection takes the cells round the stern's foot, so one cork hangs above it and one under
/// the hull past it.
const ART: [&str; 6] = [
    "...oo.....",
    "...uu.....",
    "..x.x.....",
    ".xoox.....",
    "x.uu.xx.oo",
    ".x.x.x.xuu",
];
/// The column of `ART` that lies on the hull's last one.
const STERN: i32 = 5;
/// The row of `ART` that lies on the waterline.
const WATERLINE: i32 = 3;

/// The corks of net number `n`: a dye of its own while there are dyes, then undyed cork.
#[must_use]
pub fn corks(n: u32) -> Rgb {
    let dye = usize::try_from(n).ok().and_then(|n| DYES.get(n));
    dye.copied().unwrap_or(UNDYED)
}

/// Paints the scrap at `stern`, the hull's last column and its waterline row, trailing the way
/// `dir` points (+1 right, -1 left), `k` pixels to a pixel of it, with corks of colour `corks`.
/// A pixel `ship` holds is left alone.
pub fn paint_scrap(
    canvas: &mut Canvas,
    k: i32,
    stern: (i32, i32),
    dir: i32,
    corks: Rgb,
    ship: &dyn Fn(i32, i32) -> bool,
) {
    for (row, line) in (0..).zip(ART) {
        for (col, mark) in (0..).zip(line.bytes()) {
            let colour = match mark {
                b'o' => corks,
                b'u' => shade(corks, WET),
                b'x' => TWINE,
                _ => continue,
            };
            let (out, down) = ((STERN - col) * k, (row - WATERLINE) * k);
            for (dx, dy) in (0..k).flat_map(|dy| (0..k).map(move |dx| (dx, dy))) {
                let (x, y) = (stern.0 + dir * (out - dx), stern.1 + down - dy);
                if !ship(x, y) {
                    canvas.set(x, y, colour);
                }
            }
        }
    }
}
