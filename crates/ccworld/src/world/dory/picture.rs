//! A dory as a picture to place over the cells: the box of the pixels it paints and those
//! pixels, with how much of each is the boat's (docs/decisions/0180).
//!
//! Must not know: where a dory is, what covers it, how a picture reaches the screen.

use std::sync::OnceLock;

use ccworld_term::Picture;

use super::sprite;
use crate::world::canvas::Canvas;
use crate::world::cutout::{self, Box2};

#[cfg(test)]
mod tests;

/// Which picture a dory shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// The boat's length in picture pixels: 7 or 13.
    pub size: i32,
    /// Whether the bow points right.
    pub right: bool,
}

/// Room round the point a dory is placed at, more than any boat and its glow reach.
const AROUND: i32 = 24;

impl Look {
    /// How many looks there are.
    pub const COUNT: usize = 4;

    /// This look's number, under `COUNT`.
    pub fn index(self) -> usize {
        usize::from(self.size >= 13) * 2 + usize::from(self.right)
    }

    /// The box of the boat with its glow, as `(x, y)` from the point [`super::paint_dory`] is
    /// given and its size.
    pub fn bounds(self) -> Box2 {
        static KEPT: OnceLock<[Box2; Look::COUNT]> = OnceLock::new();
        let all = KEPT.get_or_init(|| {
            [(7, false), (7, true), (13, false), (13, true)]
                .map(|(size, right)| measure(Look { size, right }))
        });
        all[self.index()]
    }

    /// The pixels of [`Look::bounds`], one for each picture pixel: the terminal's adapter
    /// enlarges them to the size of the cells, so that nothing scales them.
    pub fn picture(self) -> Picture {
        let (x, y, w, h) = self.bounds();
        let paint = |c: &mut Canvas| sprite::paint(c, (-x, -y), self.right, self.size);
        cutout::cut(&cutout::grounds((w, h), &paint), (0, 0, w, h))
    }
}

/// The box of the pixels `look` paints at all.
fn measure(look: Look) -> Box2 {
    let side = 2 * AROUND;
    let paint = |c: &mut Canvas| sprite::paint(c, (AROUND, AROUND), look.right, look.size);
    let (x, y, w, h) = cutout::painted(&cutout::grounds((side, side), &paint)).unwrap_or_default();
    (x - AROUND, y - AROUND, w, h)
}
