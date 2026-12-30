//! One ship on the sea: where its sprite sits on a frame, and the ship painted there with all
//! that is around it, or handed out as pictures while only what lies on the water is painted.
//!
//! Must not know: sessions, files, cells.

use super::super::crystal::{is_pale, paint_crystal};
use super::super::distress::{Blaze, fire_age, paint_fire};
use super::super::extent::Rect;
use super::super::frost::{frost_share, paint_ice_collar};
use super::super::ship::flag;
use super::super::sprite::Sprite;
use super::built::Built;
use super::pieces::{self, Riding, Sink};
use super::{BOB_RATE, Canvas, DrawnShip, Fx, ONE, ShipDraw, View, around, bob_row, flag_pose, fx};

/// A ship's sprite and where it sits on this frame.
#[derive(Clone, Copy)]
pub(super) struct Placed<'a> {
    /// The sprite, already mirrored if the ship faces left.
    pub(super) sprite: &'a Sprite,
    /// Left edge on the canvas.
    pub(super) x: i32,
    /// Waterline row this frame, bob included.
    pub(super) wl: i32,
    /// The hull's first column on the canvas.
    pub(super) hx0: i32,
    /// The hull's last column on the canvas.
    pub(super) hx1: i32,
    /// Faces left.
    pub(super) mirror: bool,
}

impl Placed<'_> {
    /// Top row of the sprite on the canvas.
    pub(super) fn top(&self) -> i32 {
        self.wl - self.sprite.height() + 1
    }

    /// The stern column and the direction a wake trails in (+1 right, -1 left).
    pub(super) fn stern(&self) -> (i32, i32) {
        if self.mirror {
            (self.hx1, 1)
        } else {
            (self.hx0, -1)
        }
    }

    /// The bow column.
    pub(super) fn bow(&self) -> i32 {
        if self.mirror { self.hx0 } else { self.hx1 }
    }
}

/// Draws one ship, from the sprite `built` for it, with everything around it, at scene time
/// `now.0` with its signal flag `now.1` of the way up its halyard. With `pieces`, only what
/// lies on the sea is painted, the wake and a fire's glow on the water, and what rides with
/// the hull goes there as pictures.
pub(super) fn ship_on_sea(
    canvas: &mut Canvas,
    view: &View,
    draw: &ShipDraw,
    built: &mut Built,
    now: (Fx, Fx),
    pieces: Option<&mut Sink>,
) -> DrawnShip {
    let time = now.0;
    let share = draw.fx.frozen_ms.map_or(0, frost_share);
    built.frost(share);
    if draw.fx.cold > 0 {
        built.grow_crystal(view.k);
    }
    let (sx, rest) = view.to_screen(draw.x, draw.y);
    // Locked in ice from the first of it: a crystal riding the swell would redraw every cell of
    // its block at each step (about 2 KB a frame over twelve ships, on a budget with 900 B to spare).
    let bob = if draw.fx.frozen_ms.is_some() || draw.fx.cold > 0 {
        0
    } else {
        bob_row(BOB_RATE, view.k, draw.phase, time)
    };
    let mid = 3 + built.len / 2;
    let tw = built.sprite.width();
    let x = sx - if draw.mirror { tw - 1 - mid } else { mid };
    if pieces.is_some() {
        let cold = if built.crystal().is_some() {
            draw.fx.cold
        } else {
            0
        };
        // The ground the crystal's outline has to show on, read off both ends of the hull.
        let ground = |hx: i32| canvas.get(x + hx, rest).is_some_and(is_pale);
        let riding = Riding {
            k: view.k,
            share,
            cold,
            pale: cold > 0 && ground(built.hull.0 - 2) && ground(built.hull.1 + 2),
            cable: draw.cable,
            fire: draw.fx.error_ms.and_then(fire_age),
            corks: draw.fx.corks,
        };
        pieces::hold(built, view, riding);
    }
    let built = &*built;
    let placed = Placed {
        x,
        wl: rest + bob,
        hx0: x + built.hull.0,
        hx1: x + built.hull.1,
        mirror: draw.mirror,
        sprite: built.sprite_at(share),
    };
    let drawn = drawn_at(built, &placed, rest, view);
    let Some(sink) = pieces else {
        in_cells(canvas, view, draw, built, &placed, &drawn, now);
        return drawn;
    };
    if draw.wake {
        // On the water at rest, as in the cells.
        around::wake(canvas, view, &Placed { wl: rest, ..placed });
    }
    let burning = draw.fx.error_ms;
    if let Some(fire) = burning.and_then(|ms| Blaze::of(view, &drawn, bob, draw.key, (ms, time))) {
        fire.on_water(canvas, view);
    }
    pieces::ride(sink, view, draw, built, (&placed, &drawn), now);
    drawn
}

/// Paints the ship `built` at `placed`, with everything around it, as cells show it: the way
/// of a terminal that lays no pictures over them.
fn in_cells(
    canvas: &mut Canvas,
    view: &View,
    draw: &ShipDraw,
    built: &Built,
    placed: &Placed,
    drawn: &DrawnShip,
    now: (Fx, Fx),
) {
    let (time, raised) = now;
    let share = draw.fx.frozen_ms.map_or(0, frost_share);
    around::shadow(canvas, view, placed);
    around::reflection(canvas, view, placed);
    if draw.wake {
        // On the water at rest: foam lies on the sea and does not rise and fall with the hull.
        let level = Placed {
            wl: drawn.waterline,
            ..*placed
        };
        around::wake(canvas, view, &level);
    }
    if draw.cable {
        around::cable(canvas, view, placed);
    }
    canvas.lay(built.layer_at(share), (placed.x, placed.top()));
    if let Some(ice) = built.crystal().filter(|_| draw.fx.cold > 0) {
        let at = (placed.x, placed.top());
        paint_crystal(canvas, view, ice, at, draw.fx.cold, (draw.key, time));
    }
    signal_flag(canvas, placed, built, raised, flag_pose(time, draw.key));
    paint_ice_collar(canvas, view, drawn, share);
    if let Some(ms) = draw.fx.error_ms {
        let bob = placed.wl - drawn.waterline;
        paint_fire(canvas, view, drawn, bob, draw.key, ms, time);
    }
    around::scrap(canvas, view, placed, draw.fx.corks);
    around::glow(canvas, view, placed, &built.lanterns);
}

/// Where the ship `built`, placed at `placed` with its waterline at rest in row `rest`, ends
/// up: its boxes, which no painting changes.
pub(super) fn drawn_at(built: &Built, placed: &Placed, rest: i32, view: &View) -> DrawnShip {
    let sprite = placed.sprite;
    let (x, th) = (placed.x, sprite.height());
    let (x0, top, x1) = (x, rest - th + 1, x + sprite.width() - 1);
    // The bowsprit, the jib and the rope to the bow stand out past the hull, so the body is the
    // hull's columns: a box that held them would be centred on the bow tip, not the ship.
    let hull_box = sprite.bounds_in(built.hull).map_or(
        Rect {
            x0: x + built.hull.0,
            y0: top,
            x1: x + built.hull.1,
            y1: rest,
        },
        |(bx0, by0, bx1, by1)| Rect {
            x0: x + bx0,
            y0: top + by0,
            x1: x + bx1,
            y1: top + by1,
        },
    );
    // A cold ship's marker goes round the whole block of ice, which stands out past the hull and
    // is the thing to be seen; the box is the grown crystal's joined to the hull's, so it does
    // not creep as the ice rises, and its middle is the block's, not the hull's.
    let body = built
        .crystal()
        .map_or(hull_box, |shape| hull_box.union(shape.reach((x0, top))));
    DrawnShip {
        x0,
        top,
        x1,
        waterline: rest,
        spot: (
            i32::midpoint(placed.hx0, placed.hx1),
            rest - view.len(fx(5), 1),
        ),
        body,
        bare: hull_box,
    }
}

/// The signal flag of the ship `built`, drawn over its sprite at `placed`: the staff, and the
/// cloth `raised` of the way up the halyard (`ONE` is the top) with its fold in pose `pose`.
/// It flies towards the bow, so to the left on a ship that faces left.
fn signal_flag(canvas: &mut Canvas, placed: &Placed, built: &Built, raised: Fx, pose: i32) {
    let Some(colour) = built.look.flag else {
        return;
    };
    let run = built.halyard;
    let (x, top) = (placed.x + run.x, placed.top());
    let row = run.deck + (run.top - run.deck) * raised / ONE;
    let dir = if placed.mirror { -1 } else { 1 };
    let put = &mut |px, py, c| canvas.set(px, py, c);
    flag::staff(put, x, top + run.top, top + run.mast_top);
    flag::cloth(put, (x, top + row), dir, built.len, colour, pose);
}
