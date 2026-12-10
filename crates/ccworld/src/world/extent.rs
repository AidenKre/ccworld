//! The pixel box that holds a ship and everything drawn as part of it, which a mark that has to
//! take in the whole ship, dories and smoke included, would enclose. It is built from where
//! things rest, not from where they are this tick, so it does not shake with the bob of the
//! hull or the sway of a dory.
//!
//! Must not know: sessions, files, cells, how anything is drawn round it.

#[cfg(test)]
mod tests;

use super::dory::{dory_rest_points, dory_size};
use super::fixed::fx;
use super::fleet_draw::{DrawnShip, ShipDraw};
use super::geo::View;

/// An inclusive box of picture pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    /// Left column.
    pub x0: i32,
    /// Top row.
    pub y0: i32,
    /// Right column.
    pub x1: i32,
    /// Bottom row.
    pub y1: i32,
}

impl Rect {
    /// The smallest box holding both.
    #[must_use]
    pub fn union(self, other: Rect) -> Rect {
        Rect {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }
}

/// The box of the ship `draw` whose sprite is at `drawn`: the sprite with room for its bob,
/// shadow and reflection, the flag, the lanterns' glow and the fire's smoke, the ice collar,
/// and every dory it has out with the room it drifts in. `extra` holds boxes of anything else
/// that belongs to the ship, such as a cover of ice that reaches past the sprite; the box
/// grows to hold them. The selection marker does not use it: it is centred on the hull and
/// sails alone (`DrawnShip::body`).
///
/// A cover of ice over a frozen ship is not part of the box until the caller passes its box in
/// `extra`; nothing does yet.
///
/// The flare of a ship that has just caught fire is left out: it flies up and fades within
/// four seconds and is not a mark of the ship's state.
#[must_use]
pub fn ship_reach(view: &View, draw: &ShipDraw, drawn: &DrawnShip, extra: &[Rect]) -> Rect {
    let k = view.k;
    // The collar of ice reaches 4 world units past both ends and the shadow 5 pixels past the
    // stern; the bob moves the hull by up to a pixel per zoom step.
    let side = view.len(fx(5), 3);
    let smoke = if draw.fx.error_ms.is_some() {
        view.len(fx(16), 5) + 3 * k
    } else {
        0
    };
    let hull = Rect {
        x0: drawn.x0 - side,
        y0: drawn.top - k - smoke,
        x1: drawn.x1 + side,
        // The reflection runs to six rows below the waterline at zoom 2, four at zoom 1, and
        // it bobs with the hull.
        y1: drawn.waterline + 2 + 3 * k,
    };
    // A dory is up to 7 pixels long; its bow lantern glows 3 pixels round and the foam of its
    // stern trails as far behind as the boat is long; the sway moves it by 2.5 world units
    // and the bob by 0.6.
    let boat = dory_size(view);
    let sway = view.len(fx(3), 1);
    let (across, down) = (boat - 1 + sway, sway + 3);
    dory_rest_points(view, draw)
        .into_iter()
        .map(|(x, y)| Rect {
            x0: x - across,
            y0: y - 1 - down,
            x1: x + boat + across,
            y1: y + boat + down,
        })
        .chain(extra.iter().copied())
        .fold(hull, Rect::union)
}
