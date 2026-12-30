//! Tests that the box a ship reports for what it draws (`DrawnShip::body`) is the box of the
//! hull, masts and sails alone, and that the selection marker round it is centred on it.

use super::*;
use crate::ui::marker::{Marker, Phase};
use crate::world::crystal::FULL;
use crate::world::geo::View;
use crate::world::scene::{Scene, SceneInput};
use crate::world::ship::{Rig, Sails, hull_len, ship_sprite_unflagged};
use crate::world::sprite::Sprite;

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

/// The ship's sprite as pasted: made on its own, turned round for a ship that faces left.
fn sprite_of(view: &View, ship: &ShipDraw) -> Sprite {
    let made = ship_sprite_unflagged(view.len(hull_len(ship.look.rig), 9), &ship.look);
    if ship.mirror {
        made.sprite.flip_h()
    } else {
        made.sprite
    }
}

/// The columns of `sprite` that touch the water, first and last: the hull, which has no
/// bowsprit, jib or rope in it. Read from the sprite's two bottom rows, as the ship's hull is.
fn hull_columns(sprite: &Sprite) -> (i32, i32) {
    let bottom = sprite.height() - 1;
    let touching: Vec<i32> = (0..sprite.width())
        .filter(|&x| {
            sprite
                .get(x, bottom)
                .or(sprite.get(x, bottom - 1))
                .is_some()
        })
        .collect();
    (touching[0], touching[touching.len() - 1])
}

/// The painted pixels of `sprite`, as (x, y).
fn painted_pixels(sprite: &Sprite) -> Vec<(i32, i32)> {
    (0..sprite.height())
        .flat_map(|y| (0..sprite.width()).map(move |x| (x, y)))
        .filter(|&(x, y)| sprite.get(x, y).is_some())
        .collect()
}

/// The box of the hull and of the masts and sails standing over it: the columns of the hull,
/// from the highest painted pixel in them down to the waterline. The bowsprit, the jib and the
/// rope to the bow stand out past the hull's end and are not in it. `drawn` is the sprite's
/// box on the canvas.
fn expected_body(view: &View, ship: &ShipDraw, drawn: &DrawnShip) -> Rect {
    let sprite = sprite_of(view, ship);
    let (h0, h1) = hull_columns(&sprite);
    let all = painted_pixels(&sprite);
    let top = all
        .iter()
        .filter(|p| (h0..=h1).contains(&p.0))
        .map(|p| p.1)
        .min()
        .expect("a painted pixel over the hull");
    let bottom = all.iter().map(|p| p.1).max().expect("a painted pixel");
    Rect {
        x0: drawn.x0 + h0,
        y0: drawn.top + top,
        x1: drawn.x0 + h1,
        y1: drawn.top + bottom,
    }
}

/// The box of everything of `ship`'s sprite, bowsprit and jib included, on the canvas.
fn whole_sprite_box(view: &View, ship: &ShipDraw, drawn: &DrawnShip) -> Rect {
    let all = painted_pixels(&sprite_of(view, ship));
    Rect {
        x0: drawn.x0 + all.iter().map(|p| p.0).min().expect("a pixel"),
        y0: drawn.top + all.iter().map(|p| p.1).min().expect("a pixel"),
        x1: drawn.x0 + all.iter().map(|p| p.0).max().expect("a pixel"),
        y1: drawn.top + all.iter().map(|p| p.1).max().expect("a pixel"),
    }
}

#[test]
fn the_body_is_the_hull_and_the_masts_over_it_without_the_bow_tip() {
    for k in [1, 2] {
        let view = View::new(k);
        for rig in [Rig::Ship, Rig::Brig, Rig::Sloop] {
            for sails in [Sails::Set, Sails::Slack, Sails::Half, Sails::Furled] {
                for mirror in [false, true] {
                    let ship = plain(&view, rig, sails, mirror);
                    let (with, bare, drawn, w) = paint_with_and_without(k, &ship);
                    let ink = changed_box(&with, &bare, w, drawn.waterline).expect("drawn");
                    let want = expected_body(&view, &ship, &drawn);
                    let all = whole_sprite_box(&view, &ship, &drawn);
                    let tag = format!("k={k} {rig:?} {sails:?} mirror={mirror}");
                    assert_eq!(drawn.body, want, "{tag}");
                    // The bowsprit, jib and rope reach past the hull at the bow, so the whole
                    // sprite is wider than the body on that side and on that side only.
                    let (bow, stern) = if mirror {
                        (want.x0 - all.x0, all.x1 - want.x1)
                    } else {
                        (all.x1 - want.x1, want.x0 - all.x0)
                    };
                    assert!(bow >= 2 * k, "{tag}: the bow tip is {bow} past the hull");
                    assert_eq!(stern, 0, "{tag}: nothing reaches past the stern");
                    // Everything the ship changed above its waterline is the sprite and the
                    // glow of its lanterns, which reaches 4 pixels at most.
                    assert!(ink.x0 <= all.x0 && ink.x0 >= all.x0 - 4, "{tag}: {ink:?}");
                    assert!(ink.x1 >= all.x1 && ink.x1 <= all.x1 + 4, "{tag}: {ink:?}");
                    assert!(ink.y0 <= want.y0 && ink.y0 >= want.y0 - 4, "{tag}: {ink:?}");
                    assert!(ink.y1 == want.y1, "{tag}: {ink:?} {want:?}");
                    // The sprite's own box has room round the drawing: the body is inside it.
                    assert!(drawn.body.x0 >= drawn.x0 && drawn.body.x1 <= drawn.x1);
                    assert!(drawn.body.y0 >= drawn.top && drawn.body.y1 <= drawn.waterline);
                }
            }
        }
    }
}

#[test]
fn the_body_is_centred_on_the_hull_for_every_rig_at_both_zooms_and_both_ways() {
    for k in [1, 2] {
        let view = View::new(k);
        for rig in [Rig::Ship, Rig::Brig, Rig::Sloop] {
            for mirror in [false, true] {
                let ship = plain(&view, rig, Sails::Set, mirror);
                let (_, _, drawn, _) = paint_with_and_without(k, &ship);
                let sprite = sprite_of(&view, &ship);
                let (h0, h1) = hull_columns(&sprite);
                let tag = format!("k={k} {rig:?} mirror={mirror}");
                // Twice the middle of the hull's columns on the canvas, to the half pixel.
                let hull = 2 * drawn.x0 + h0 + h1;
                assert_eq!(drawn.body.x0 + drawn.body.x1, hull, "{tag}");
                // And the hull's middle is where the ship was put, within a pixel (a hull of an
                // even length has no middle column, so the ship is put on one side of it).
                let put = 2 * view.to_screen(ship.x, ship.y).0;
                assert!((hull - put).abs() <= 2, "{tag}: hull {hull} put {put}");
                // The whole sprite, bowsprit and all, is not: that is what pulled the box off.
                let all = whole_sprite_box(&view, &ship, &drawn);
                assert!(
                    (all.x0 + all.x1 - hull).abs() >= 3,
                    "{tag}: the sprite's box {all:?} is as centred as the hull"
                );
            }
        }
    }
}

#[test]
fn the_marker_is_centred_on_the_hull_and_the_bow_tip_clears_its_sides() {
    for k in [1, 2] {
        let view = View::new(k);
        for rig in [Rig::Ship, Rig::Brig, Rig::Sloop] {
            for mirror in [false, true] {
                let ship = plain(&view, rig, Sails::Set, mirror);
                let (with, _, drawn, w) = paint_with_and_without(k, &ship);
                let rows = (4 * k, 4 * k * 37);
                let marker = Marker::round(drawn.body, k, rows);
                let tag = format!("k={k} {rig:?} mirror={mirror}");
                let sprite = sprite_of(&view, &ship);
                let (h0, h1) = hull_columns(&sprite);
                // At rest and stepped in, the brackets are centred on the hull exactly.
                for phase in [Phase::Flare, Phase::Lit, Phase::Dim] {
                    let mut canvas = Canvas::new(w, i32::try_from(with.len()).unwrap_or(0) / w);
                    let blank = canvas.pixels().to_vec();
                    marker.paint(&mut canvas, phase);
                    let painted =
                        changed_box(canvas.pixels(), &blank, w, i32::MAX).expect("painted");
                    assert_eq!(painted, marker.outer_in(phase), "{tag} {phase:?}");
                    assert_eq!(
                        painted.x0 + painted.x1,
                        2 * drawn.x0 + h0 + h1,
                        "{tag} {phase:?}"
                    );
                    // No bracket lies on a pixel of the ship, the bow tip included.
                    let bars = differing(canvas.pixels(), &blank, w);
                    for (x, y) in painted_pixels(&sprite) {
                        assert!(
                            !bars.contains(&(drawn.x0 + x, drawn.top + y)),
                            "{tag} {phase:?}: a bracket on the ship at {x},{y}"
                        );
                    }
                }
                // The mast tops and the hull's ends are inside the brackets.
                let (top, bottom) = (drawn.body.y0, drawn.body.y1);
                assert!(marker.outer.y0 < top && marker.outer.y1 > bottom, "{tag}");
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
        // The dories are on the water, so the test would notice a body that took them in.
        let ink_a = changed_box(&with_a, &bare_a, w, i32::MAX).expect("drawn");
        let ink_c = changed_box(&with_c, &bare_c, w, i32::MAX).expect("drawn");
        assert_eq!(ink_c, ink_a, "k={k}: the dories are not painted into it");
        let mut scene = Scene::new(k);
        scene.paint(&SceneInput {
            t_ms: 0,
            ships: std::slice::from_ref(&crewed),
            spotlight: None,
            alarm: false,
            ice: 0,
        });
        let outside = scene.dories().iter().any(|d| {
            let (x, y, wide, high) = d.look.bounds();
            let (x0, y0) = (d.at.0 + x, d.at.1 + y);
            let (x1, y1) = (x0 + wide - 1, y0 + high - 1);
            x0 < ink_a.x0 || x1 > ink_a.x1 || y0 < ink_a.y0 || y1 > ink_a.y1
        });
        assert!(outside, "k={k}: a dory lies past {ink_a:?}");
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
                    marker.paint(&mut canvas, Phase::Lit);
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

#[test]
fn a_cold_ships_body_is_centred_on_its_block_of_ice_which_holds_the_hull() {
    for k in [1, 2] {
        let view = View::new(k);
        for rig in [Rig::Ship, Rig::Brig, Rig::Sloop] {
            for mirror in [false, true] {
                let warm = plain(&view, rig, Sails::Set, mirror);
                let (_, _, hull, _) = paint_with_and_without(k, &warm);
                let all = whole_sprite_box(&view, &warm, &hull);
                for cold in [64, 128, FULL] {
                    let (_, _, ice, _) = paint_with_and_without(k, &chilled(warm.clone(), cold));
                    let tag = format!("k={k} {rig:?} mirror={mirror} cold={cold}");
                    let (h, b) = (hull.body, ice.body);
                    assert!(b.x0 <= h.x0 - k && b.x1 >= h.x1 + k, "{tag}: {b:?} {h:?}");
                    assert!(b.y0 < h.y0, "{tag}");
                    // The block wraps the bow tip too, so its middle lies from the hull's
                    // middle towards the bow and no further than the tip's end.
                    let toward_bow = if mirror { -1 } else { 1 };
                    let shift = toward_bow * ((b.x0 + b.x1) - (h.x0 + h.x1));
                    let tip = if mirror { h.x0 - all.x0 } else { all.x1 - h.x1 };
                    assert!(
                        (0..=2 * tip).contains(&shift),
                        "{tag}: shift {shift} tip {tip}"
                    );
                }
            }
        }
    }
}
