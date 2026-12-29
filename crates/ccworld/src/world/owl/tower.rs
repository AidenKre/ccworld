//! Which picture pixels the lighthouse covers, so an owl on the far side of its circle can pass
//! behind it. The tower lies in the static layer, under everything drawn each frame, so draw
//! order cannot hide an owl; this mask does. It follows the shapes `things::lighthouse` paints:
//! the banded tower, the gallery rail, the lantern, its roof and the mast, as the composer's
//! views draw them (`View::sized`).
//!
//! Must not know: owls, colours, anything else on the island.

use crate::world::fixed::fx;
use crate::world::geo::{LIGHT, View};
use crate::world::things::lantern_size;

/// The lighthouse's pixels in one view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tower {
    /// The foot of the tower, the screen point of `LIGHT`.
    foot: (i32, i32),
    /// The tower's height in pixels.
    tall: i32,
    /// The widths of its lower, middle and upper thirds.
    widths: (i32, i32, i32),
    /// The lantern's half width and height.
    lantern: (i32, i32),
}

impl Tower {
    /// The lighthouse of `view`.
    pub fn of(view: &View) -> Tower {
        let z = |v: i32, lo: i32| view.len(fx(v), lo);
        Tower {
            foot: view.to_screen(LIGHT.0, LIGHT.1),
            tall: z(37, 1),
            widths: (z(8, 3), z(7, 3), z(5, 3)),
            lantern: lantern_size(view),
        }
    }

    /// The tower's middle column and the top row of its roof, where the mast stands.
    pub fn peak(&self) -> (i32, i32) {
        let roof = self.foot.1 - self.tall - 1 - self.lantern.1 - 1;
        (self.foot.0, roof - 1)
    }

    /// The tower's middle column and the row of its foot.
    #[cfg(test)]
    pub fn foot(&self) -> (i32, i32) {
        self.foot
    }

    /// Whether the lighthouse covers pixel `(x, y)`.
    pub fn covers(&self, x: i32, y: i32) -> bool {
        let (cx, base) = self.foot;
        let up = base - y;
        if (0..=self.tall).contains(&up) {
            let span = if 3 * up < self.tall {
                self.widths.0
            } else if 3 * up < 2 * self.tall {
                self.widths.1
            } else {
                self.widths.2
            };
            let left = cx - span / 2;
            return (left..left + span).contains(&x);
        }
        let rail = base - self.tall - 1;
        let half = self.widths.2 / 2 + 2;
        if y == rail {
            return (cx - half..=cx + half).contains(&x);
        }
        let (lw, lh) = self.lantern;
        if (rail - lh..rail).contains(&y) {
            return (cx - lw..=cx + lw).contains(&x);
        }
        let roof = rail - lh - 1;
        for (i, hw) in [(0, lw + 1), (1, lw - 1)] {
            if y == roof - i {
                return (cx - hw..=cx + hw).contains(&x);
            }
        }
        let tip = roof - 3;
        x == cx && (tip..roof).contains(&y)
    }
}
