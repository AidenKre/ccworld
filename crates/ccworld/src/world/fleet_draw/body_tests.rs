//! Tests that the box a ship reports for what it draws (`DrawnShip::body`) is the box of the
//! hull, masts and sails alone, and that the selection marker round it is centred on it.

use super::*;
use crate::ui::marker::Marker;
use crate::world::crystal::FULL;
use crate::world::geo::View;
use crate::world::scene::{Scene, SceneInput};
use crate::world::ship::{Rig, Sails, hull_len, ship_sprite_unflagged};

/// A ship with no lanterns, flag, wake or cable, so that above its waterline it draws only
/// its hull, masts and sails.
fn plain(view: &View, rig: Rig, sails: Sails, mirror: bool) -> ShipDraw {
    let (x, y) = view.to_world(60 * view.k, 90 * view.k);
    ShipDraw {
        look: ShipLook {
            rig,
            sails,
            ports_lit: 0,
            ports_red: false,
            flag: None,
            masthead: None,
            seed: 5,
        },
        x,
        y,
        mirror,
        wake: false,
        cable: false,
        phase: 0,
        key: 5,
        fx: ShipFx::default(),
    }
}

/// The ship's scene pixels, the same scene without it, and the box the scene gave the ship.
fn paint_with_and_without(k: i32, ship: &ShipDraw) -> (Vec<Rgb>, Vec<Rgb>, DrawnShip, i32) {
    let mut scene = Scene::new(k);
    let mut paint = |ships: &[ShipDraw]| {
        let input = SceneInput {
            t_ms: 0,
            ships,
            spotlight: None,
            alarm: false,
            ice: 0,
        };
        let (canvas, drawn) = scene.paint(&input);
        (canvas.pixels().to_vec(), drawn, canvas.width())
    };
    let (bare, _, w) = paint(&[]);
    let (with, drawn, _) = paint(std::slice::from_ref(ship));
    (with, bare, drawn[0], w)
}

/// The box of the pixels the ship changed on or above its waterline row: below it are only
/// its shadow and reflection.
fn changed_box(with: &[Rgb], bare: &[Rgb], w: i32, waterline: i32) -> Option<Rect> {
    let mut found: Option<Rect> = None;
    for (i, (a, b)) in with.iter().zip(bare).enumerate() {
        let (x, y) = (
            i32::try_from(i).unwrap_or(0) % w,
            i32::try_from(i).unwrap_or(0) / w,
        );
        if a != b && y <= waterline {
            let here = Rect {
                x0: x,
                y0: y,
                x1: x,
                y1: y,
            };
            found = Some(found.map_or(here, |f| f.union(here)));
        }
    }
    found
}

/// The box of the hull, masts and sails of `ship`, from its sprite made on its own: the sprite's
/// painted pixels (turned round for a ship that faces left), placed at the corner of the sprite's
/// box `drawn`.
fn expected_body(view: &View, ship: &ShipDraw, drawn: &DrawnShip) -> Rect {
    let made = ship_sprite_unflagged(view.len(hull_len(ship.look.rig), 9), &ship.look);
    let sprite = if ship.mirror {
        made.sprite.flip_h()
    } else {
        made.sprite
    };
    let mut seen = (0..sprite.height())
        .flat_map(|y| (0..sprite.width()).map(move |x| (x, y)))
        .filter(|&(x, y)| sprite.get(x, y).is_some());
    let first = seen.next().expect("a painted pixel");
    let (x0, y0, x1, y1) = seen.fold((first.0, first.1, first.0, first.1), |b, (x, y)| {
        (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y))
    });
    Rect {
        x0: drawn.x0 + x0,
        y0: drawn.top + y0,
        x1: drawn.x0 + x1,
        y1: drawn.top + y1,
    }
}

/// Twice the middle of `r`: whole numbers for either parity of its size.
fn twice_middle(r: Rect) -> (i32, i32) {
    (r.x0 + r.x1, r.y0 + r.y1)
}

#[test]
fn the_body_is_the_box_of_the_hull_masts_and_sails() {
    for k in [1, 2] {
        let view = View::new(k);
        for rig in [Rig::Ship, Rig::Brig, Rig::Sloop] {
            for sails in [Sails::Set, Sails::Half, Sails::Furled] {
                for mirror in [false, true] {
                    let ship = plain(&view, rig, sails, mirror);
                    let (with, bare, drawn, w) = paint_with_and_without(k, &ship);
                    let ink = changed_box(&with, &bare, w, drawn.waterline).expect("drawn");
                    let want = expected_body(&view, &ship, &drawn);
                    assert_eq!(drawn.body, want, "k={k} {rig:?} {sails:?} mirror={mirror}");
                    // Everything the ship changed above its waterline is the body and the glow
                    // of its lanterns, which reaches 4 pixels at most.
                    assert!(
                        ink.x0 <= want.x0 && ink.x0 >= want.x0 - 4,
                        "{ink:?} {want:?}"
                    );
                    assert!(
                        ink.x1 >= want.x1 && ink.x1 <= want.x1 + 4,
                        "{ink:?} {want:?}"
                    );
                    assert!(
                        ink.y0 <= want.y0 && ink.y0 >= want.y0 - 4,
                        "{ink:?} {want:?}"
                    );
                    assert!(ink.y1 == want.y1, "{ink:?} {want:?}");
                    // The sprite's own box has room round the drawing: the body is inside it.
                    assert!(drawn.body.x0 >= drawn.x0 && drawn.body.x1 <= drawn.x1);
                    assert!(drawn.body.y0 >= drawn.top && drawn.body.y1 <= drawn.waterline);
                }
            }
        }
    }
}

#[test]
fn the_marker_is_centred_on_the_ship_within_a_pixel_at_both_zooms() {
    for k in [1, 2] {
        let view = View::new(k);
        for rig in [Rig::Ship, Rig::Brig, Rig::Sloop] {
            for mirror in [false, true] {
                let ship = plain(&view, rig, Sails::Set, mirror);
                let (with, bare, drawn, w) = paint_with_and_without(k, &ship);
                let ink = changed_box(&with, &bare, w, drawn.waterline).expect("drawn");
                let rows = (4 * k, 4 * k * 37);
                let marker = Marker::round(drawn.body, k, rows);
                let mut canvas = Canvas::new(w, i32::try_from(with.len()).unwrap_or(0) / w);
                let blank = canvas.pixels().to_vec();
                marker.paint(&mut canvas, Rgb::new(255, 204, 0));
                let painted = changed_box(canvas.pixels(), &blank, w, i32::MAX).expect("painted");
                let (m, s) = (
                    twice_middle(painted),
                    twice_middle(expected_body(&view, &ship, &drawn)),
                );
                assert!(
                    (m.0 - s.0).abs() <= 2 && (m.1 - s.1).abs() <= 2,
                    "k={k} {rig:?} mirror={mirror}: marker {m:?} ship {s:?}"
                );
                // The glow of a lantern widens what the ship changed by a pixel or two, which
                // moves the middle by as much.
                let g = twice_middle(ink);
                assert!((m.0 - g.0).abs() <= 4 && (m.1 - g.1).abs() <= 4);
                assert_eq!(painted, marker.painted());
                assert!(painted.x0 < ink.x0 && painted.x1 > ink.x1);
                assert!(painted.y0 < ink.y0 && painted.y1 > ink.y1);
            }
        }
    }
}

#[test]
fn dories_out_do_not_widen_the_body_the_marker_is_centred_on() {
    use crate::world::dory::{Crew, DoryPhase, MAX_DORIES};
    for k in [1, 2] {
        let view = View::new(k);
        let alone = plain(&view, Rig::Ship, Sails::Set, false);
        let mut crewed = alone.clone();
        crewed.fx.crew = Crew {
            phases: [DoryPhase::Out; MAX_DORIES],
        };
        let (with_a, bare_a, without, w) = paint_with_and_without(k, &alone);
        let (with_c, bare_c, drawn, _) = paint_with_and_without(k, &crewed);
        assert_eq!(drawn.body, without.body, "k={k}");
        assert_eq!(drawn.body, expected_body(&view, &crewed, &drawn), "k={k}");
        // The dories are drawn, so the test would notice a body that took them in.
        let ink_a = changed_box(&with_a, &bare_a, w, i32::MAX).expect("drawn");
        let ink_c = changed_box(&with_c, &bare_c, w, i32::MAX).expect("drawn");
        assert_ne!(ink_c, ink_a, "k={k}: the dories add pixels to the picture");
        assert!(
            ink_c.x0 < ink_a.x0
                || ink_c.x1 > ink_a.x1
                || ink_c.y0 < ink_a.y0
                || ink_c.y1 > ink_a.y1,
            "k={k}: {ink_c:?} within {ink_a:?}"
        );
    }
}

/// The pixels where `a` and `b` differ, as `(x, y)`, over a picture `w` pixels wide.
fn differing(a: &[Rgb], b: &[Rgb], w: i32) -> Vec<(i32, i32)> {
    let w = usize::try_from(w).unwrap_or(1);
    (0..a.len())
        .filter(|&i| a[i] != b[i])
        .map(|i| {
            (
                i32::try_from(i % w).unwrap_or(0),
                i32::try_from(i / w).unwrap_or(0),
            )
        })
        .collect()
}

/// `ship` made cold by `cold`.
fn chilled(mut ship: ShipDraw, cold: u16) -> ShipDraw {
    ship.fx.cold = cold;
    ship
}

#[test]
fn a_cold_ships_body_holds_its_whole_block_of_ice_from_the_first_of_it() {
    for k in [1, 2] {
        let view = View::new(k);
        for rig in [Rig::Ship, Rig::Brig, Rig::Sloop] {
            let warm = plain(&view, rig, Sails::Set, false);
            let (_, _, hull, _) = paint_with_and_without(k, &warm);
            let (_, _, mid, _) = paint_with_and_without(k, &chilled(warm.clone(), 128));
            let (_, _, full, _) = paint_with_and_without(k, &chilled(warm, FULL));
            let hull = hull.body;
            assert_eq!(
                mid.body, full.body,
                "k={k} {rig:?}: the box grows with the ice"
            );
            let b = full.body;
            // A point stands over each mast and the block is a pixel per step wider each side.
            assert!(b.y0 <= hull.y0 - 3 * k, "k={k} {rig:?}: {b:?} {hull:?}");
            assert!(b.x0 <= hull.x0 - k && b.x1 >= hull.x1 + k, "{b:?} {hull:?}");
            assert!(b.y1 >= hull.y1 + k, "k={k} {rig:?}: {b:?} {hull:?}");
        }
    }
}

#[test]
fn the_brackets_round_a_cold_ship_clear_the_crystal_and_hold_all_of_it() {
    for k in [1, 2] {
        let view = View::new(k);
        for rig in [Rig::Ship, Rig::Brig, Rig::Sloop] {
            for mirror in [false, true] {
                let warm = plain(&view, rig, Sails::Set, mirror);
                let (warm_picture, _, _, w) = paint_with_and_without(k, &warm);
                for cold in [64, 128, FULL] {
                    let ship = chilled(warm.clone(), cold);
                    let (with, _, drawn, _) = paint_with_and_without(k, &ship);
                    // Everything the ice changed, and the shadow and reflection a ship that no
                    // longer bobs moves with it; they lie under the crystal's bottom row.
                    let ice = differing(&with, &warm_picture, w);
                    assert!(ice.len() > 20, "no ice painted at cold={cold}");
                    let marker = Marker::round(drawn.body, k, (4 * k, 4 * k * 37));
                    let mut canvas = Canvas::new(w, i32::try_from(with.len()).unwrap_or(0) / w);
                    let blank = canvas.pixels().to_vec();
                    marker.paint(&mut canvas, Rgb::new(255, 204, 0));
                    let bars = differing(canvas.pixels(), &blank, w);
                    for (x, y) in bars {
                        assert!(
                            !ice.contains(&(x, y)) || y > drawn.waterline + k,
                            "k={k} {rig:?} mirror={mirror} cold={cold}: bracket on ice at {x},{y}"
                        );
                    }
                    // The brackets enclose the crystal above the waterline and at its sides.
                    let above = ice.iter().filter(|p| p.1 <= drawn.waterline + k);
                    let top = above.clone().map(|p| p.1).min().unwrap_or(0);
                    let (left, right) = (
                        above.clone().map(|p| p.0).min().unwrap_or(0),
                        above.map(|p| p.0).max().unwrap_or(0),
                    );
                    let inner = marker.outer;
                    assert!(
                        top > inner.y0 && left > inner.x0 && right < inner.x1,
                        "k={k} {rig:?} cold={cold}: ice {left}..{right} top {top} in {inner:?}"
                    );
                }
            }
        }
    }
}
