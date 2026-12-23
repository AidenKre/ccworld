//! What stands on the small land round the home island: the red beacon on the south-west
//! islet and the pines of the islands of the open water.
//!
//! Must not know: how an island is shaped, only where its pines stand.

use ccworld_term::Rgb;

use super::super::canvas::Canvas;
use super::super::fixed::fx;
use super::super::geo::isles::{Shown, around};
use super::{Ctx, pine};

/// The red beacon on the south-west islet.
pub(super) fn beacon(c: &mut Canvas, ctx: &Ctx) {
    let (x, y) = ctx.view.to_screen(fx(-62), fx(96));
    if !ctx.mask.is_land(x, y) {
        return;
    }
    let top = y - ctx.z(6, 3);
    c.rect((x, top), (x, y), Rgb::new(70, 74, 90), 256);
    c.blend(x, top - 1, Rgb::new(255, 80, 70), 256);
    c.glow((x, top - 1), Rgb::new(255, 60, 50), 4, 128);
}

/// The pines of every island the view shows, the farther ones first.
pub(super) fn pines(c: &mut Canvas, ctx: &Ctx) {
    let view = ctx.view;
    let mut spots: Vec<(i32, i32)> = around(
        Shown::of(view),
        view.to_world(0, view.hz),
        view.to_world(view.w, view.bottom),
    )
    .flat_map(|isle| {
        let spots: Vec<_> = isle.pines().map(|(x, y)| view.to_screen(x, y)).collect();
        spots
    })
    .collect();
    spots.sort_by_key(|&(x, y)| (y, x));
    for (x, y) in spots {
        pine(c, ctx, x, y);
    }
}
