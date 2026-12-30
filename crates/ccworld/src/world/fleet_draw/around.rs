//! What a ship draws round its hull on the water: the shadow, the reflection, the wake, the
//! anchor cable, the scrap of net and the lanterns' glow.
//!
//! Must not know: sessions, files, cells.

use ccworld_term::Rgb;

use super::super::scrap::paint_scrap;
use super::{BOW_FOAM, Canvas, FOAM, FOAM_DARK, Placed, SHADOW, View, fx};

/// The anchor cable.
const CABLE: Rgb = Rgb::new(70, 70, 84);
/// Window and stern lantern light.
const AMBER: Rgb = Rgb::new(255, 196, 92);
/// Masthead lantern light.
const GOLD: Rgb = Rgb::new(255, 214, 110);

/// A soft dark band under the hull, offset to the lower right.
pub(super) fn shadow(canvas: &mut Canvas, view: &View, placed: &Placed) {
    for dy in 1..=view.len(fx(3), 1) {
        canvas.hline(
            placed.hx0 + 2 + dy,
            placed.hx1 + 2 + dy,
            placed.wl + dy,
            SHADOW,
            alpha(108 - 26 * dy),
        );
    }
}

/// The hull's lowest rows mirrored faintly into the water.
pub(super) fn reflection(canvas: &mut Canvas, view: &View, placed: &Placed) {
    let th = placed.sprite.height();
    let rows = usize::try_from(view.len(fx(3), 1)).unwrap_or(1);
    for dy in [2, 4, 6].into_iter().take(rows) {
        for tx in 0..placed.sprite.width() {
            if let Some(col) = placed.sprite.get(tx, th - 1 - dy) {
                canvas.blend(
                    placed.x + tx + (dy / 2) % 2,
                    placed.wl + dy,
                    col,
                    alpha(51 - 6 * dy),
                );
            }
        }
    }
}

/// A trail of foam behind the stern and a little at the bow.
pub(super) fn wake(canvas: &mut Canvas, view: &View, placed: &Placed) {
    let (stern, dir) = placed.stern();
    let n = view.len(fx(22), 8);
    for i in 2..n {
        let a = 141 * (n - i) / n;
        let x = stern + dir * i;
        canvas.blend(x, placed.wl - 1 - ((i * 56 + 128) >> 8), FOAM, alpha(a));
        canvas.blend(x, placed.wl + 1 + ((i * 41 + 128) >> 8), FOAM, alpha(a));
        if i % 3 == 0 {
            canvas.blend(x, placed.wl, FOAM_DARK, alpha(a * 7 / 10));
        }
    }
    for i in 0..view.len(fx(4), 2) {
        canvas.blend(
            placed.bow() - dir * i,
            placed.wl + 1,
            BOW_FOAM,
            alpha(205 - 38 * i),
        );
    }
}

/// A cable from the bow down into the water.
pub(super) fn cable(canvas: &mut Canvas, view: &View, placed: &Placed) {
    let (bow, reach) = (placed.bow(), view.len(fx(4), 2));
    let end = if placed.mirror {
        bow - reach
    } else {
        bow + reach
    };
    canvas.line((bow, placed.wl - 2), (end, placed.wl + reach), CABLE, 179);
}

/// The scrap of net at the stern, with corks of colour `corks`, if there is one. It lies behind
/// the ship: no pixel of the sprite is covered.
pub(super) fn scrap(canvas: &mut Canvas, view: &View, placed: &Placed, corks: Option<Rgb>) {
    let Some(corks) = corks else { return };
    let (x, top) = (placed.x, placed.top());
    let ship = |px: i32, py: i32| placed.sprite.get(px - x, py - top).is_some();
    let (stern, dir) = placed.stern();
    paint_scrap(canvas, view.k, (stern, placed.wl), dir, corks, &ship);
}

/// Lantern light: gold at the masthead, amber elsewhere.
pub(super) fn glow(canvas: &mut Canvas, view: &View, placed: &Placed, lanterns: &[(i32, i32)]) {
    let top = placed.top();
    for (n, &(lx, ly)) in lanterns.iter().enumerate() {
        let (col, r) = if n == 1 {
            (GOLD, view.len(fx(6), 3))
        } else {
            (AMBER, view.len(fx(4), 2))
        };
        canvas.glow((placed.x + lx, top + ly), col, r, 128);
    }
}

/// A blend strength from an `i32` that may stray outside `0..=256`.
pub(super) fn alpha(a: i32) -> u16 {
    u16::try_from(a.clamp(0, 256)).unwrap_or(0)
}
