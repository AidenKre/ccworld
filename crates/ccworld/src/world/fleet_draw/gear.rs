//! The gear drawn round a placed ship: its anchor cable and the light of its lanterns.
//!
//! Must not know: sessions, files, cells.

use ccworld_term::Rgb;

use super::super::canvas::Canvas;
use super::super::fixed::fx;
use super::super::geo::View;
use super::Placed;

/// The anchor cable.
const CABLE: Rgb = Rgb::new(70, 70, 84);
/// Window and stern lantern light.
const AMBER: Rgb = Rgb::new(255, 196, 92);
/// Masthead lantern light.
const GOLD: Rgb = Rgb::new(255, 214, 110);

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
