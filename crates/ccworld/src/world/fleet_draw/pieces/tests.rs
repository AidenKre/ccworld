use super::super::super::canvas::Canvas;
use super::super::super::dory::Water;
use super::super::super::effects::ShipFx;
use super::super::super::fixed::{Fx, fx};
use super::super::super::geo::{CX, CY, View};
use super::super::super::ship::Rig;
use super::super::tests::{canvas, ship};
use super::super::{ShipDraw, SpriteCache, paint_fleet_cached};
use super::*;

mod lit;

const SEA: Rgb = Rgb::new(10, 20, 40);
const BLACK: Rgb = Rgb::new(0, 0, 0);
const RED: Rgb = Rgb::new(200, 30, 40);

/// Scene time `ms` milliseconds in.
fn at(ms: i32) -> Fx {
    ms * 256 / 1000
}

/// `ships` on a sea of `ground` at time `t`: as cells, or left out with their pictures.
fn fleet(cache: &mut SpriteCache, ships: &[ShipDraw], ground: Rgb, t: Fx) -> (Canvas, Vec<Piece>) {
    let view = View::new(1);
    let mut c = canvas(&view, ground);
    paint_fleet_cached(&mut c, &view, &Water::default(), ships, t, cache);
    (c, cache.pieces().to_vec())
}

/// A cache that hands the ships out as pictures.
fn pictured() -> SpriteCache {
    let mut cache = SpriteCache::default();
    cache.picture(true);
    cache
}

/// Lays `pieces` over `c` as a terminal lays them: the lowest order first, each pixel by its
/// alpha.
fn lay(c: &mut Canvas, pieces: &[Piece]) {
    let mut sorted: Vec<&Piece> = pieces.iter().collect();
    sorted.sort_by_key(|p| p.order);
    for p in sorted {
        let places = (0..i32::from(p.picture.height))
            .flat_map(|y| (0..i32::from(p.picture.width)).map(move |x| (x, y)));
        for ((x, y), px) in places.zip(p.picture.rgba.as_chunks::<4>().0.iter()) {
            let alpha = (u16::from(px[3]) * 256 + 127) / 255;
            c.blend(p.at.0 + x, p.at.1 + y, Rgb::new(px[0], px[1], px[2]), alpha);
        }
    }
}

/// The largest difference in any channel between `a` and `b`, and how many pixels differ by
/// more than `slack`.
fn apart(a: &Canvas, b: &Canvas, slack: u8) -> (u8, usize) {
    apart_but(a, b, slack, |_| BLACK)
}

/// [`apart`], passing over as much of each channel's difference as `hidden` has at that pixel.
fn apart_but(a: &Canvas, b: &Canvas, slack: u8, hidden: impl Fn(usize) -> Rgb) -> (u8, usize) {
    let gap = |(i, (p, q)): (usize, (&Rgb, &Rgb))| {
        let h = hidden(i);
        let over = |p: u8, q: u8, h: u8| p.abs_diff(q).saturating_sub(h);
        over(p.r, q.r, h.r)
            .max(over(p.g, q.g, h.g))
            .max(over(p.b, q.b, h.b))
    };
    let gaps = a.pixels().iter().zip(b.pixels()).enumerate().map(gap);
    let worst = gaps.clone().max().unwrap_or(0);
    (worst, gaps.filter(|&g| g > slack).count())
}

/// The light that `water`, a sea with its ships left out, has over `ground` at each pixel.
fn light_on(water: &Canvas, ground: Rgb) -> impl Fn(usize) -> Rgb + '_ {
    move |i| {
        let p = water.pixels()[i];
        Rgb::new(
            p.r.saturating_sub(ground.r),
            p.g.saturating_sub(ground.g),
            p.b.saturating_sub(ground.b),
        )
    }
}

/// A ship of every kind of look this module has to carry.
fn looks() -> Vec<(&'static str, ShipDraw)> {
    let plain = ship(Rig::Ship, CX, CY);
    let with = |fx: ShipFx| ShipDraw {
        fx,
        ..plain.clone()
    };
    let mut flagged = plain.clone();
    flagged.look.flag = Some(RED);
    vec![
        ("plain", plain.clone()),
        ("brig", ship(Rig::Brig, CX, CY)),
        ("sloop", ship(Rig::Sloop, CX, CY)),
        (
            "mirrored at anchor under way",
            ShipDraw {
                mirror: true,
                cable: true,
                wake: true,
                ..flagged.clone()
            },
        ),
        ("flagged", flagged),
        (
            "half frozen",
            with(ShipFx {
                frozen_ms: Some(40_000),
                ..ShipFx::default()
            }),
        ),
        (
            "cold",
            with(ShipFx {
                cold: 256,
                ..ShipFx::default()
            }),
        ),
        (
            "half cold",
            with(ShipFx {
                cold: 120,
                ..ShipFx::default()
            }),
        ),
        (
            "cold with a net",
            with(ShipFx {
                cold: 256,
                corks: Some(RED),
                ..ShipFx::default()
            }),
        ),
        (
            "catching fire",
            with(ShipFx {
                error_ms: Some(1_500),
                ..ShipFx::default()
            }),
        ),
        (
            "burning",
            with(ShipFx {
                error_ms: Some(60_000),
                ..ShipFx::default()
            }),
        ),
    ]
}

#[test]
fn the_pictures_laid_over_the_sea_are_the_ship_the_cells_show() {
    for (name, draw) in looks() {
        for ms in [0, 700, 1_300, 2_900] {
            let ships = [draw.clone()];
            // On black, light that is added and light that is blended are the same, so the
            // two agree to the rounding of a blend.
            let (cells, none) = fleet(&mut SpriteCache::default(), &ships, BLACK, at(ms));
            assert_eq!(none, [], "{name}");
            let (mut sea, pieces) = fleet(&mut pictured(), &ships, BLACK, at(ms));
            assert!(!pieces.is_empty(), "{name}");
            // A fire's glow on the water is added over the hull's lowest rows, its shadow and
            // its reflection in the cells, and lies under the hull's picture. So there, and
            // only there, the two may differ by as much as the glow.
            let burns = draw.fx.error_ms.is_some();
            let water = sea.clone();
            lay(&mut sea, &pieces);
            let (worst, many) = if burns {
                apart_but(&cells, &sea, 2, light_on(&water, BLACK))
            } else {
                apart(&cells, &sea, 2)
            };
            // Foam at the bow lies on the sea, under the picture's shadow: in the cells it
            // lies over it, so a few pixels of it come out an eighth darker.
            // And a glint lies over the lantern's light, not under it: a pixel where they meet.
            // So does a fire's smoke, which in the cells the lantern lights from above.
            let foam = match (draw.wake, draw.fx.cold > 0) {
                (true, _) => (40, 8),
                (_, true) => (30, 4),
                _ if burns => (6, 1),
                _ => (2, 0),
            };
            assert!(
                worst <= foam.0 && many <= foam.1,
                "{name} at {ms}: {worst} {many}"
            );
            // On blue water the glow of a lantern or a fire is blended, not added, so the
            // water under it comes out a little darker: by less than a tenth, in a few
            // pixels round the lights.
            let (cells, _) = fleet(&mut SpriteCache::default(), &ships, SEA, at(ms));
            let (mut sea, pieces) = fleet(&mut pictured(), &ships, SEA, at(ms));
            let water = sea.clone();
            lay(&mut sea, &pieces);
            let (worst, many) = if burns {
                apart_but(&cells, &sea, 2, light_on(&water, SEA))
            } else {
                apart(&cells, &sea, 2)
            };
            // The fire's light falls on water the glow has lit already, which the picture's
            // blend was not made over: darker by a little more.
            let dim = if burns { 28 } else { 24 };
            assert!(worst <= foam.0.max(dim), "{name} at {ms}: {worst}");
            assert!(many < 420, "{name} at {ms}: {many} pixels");
        }
    }
}

#[test]
fn a_pictured_ship_leaves_the_sea_untouched_but_for_what_lies_on_it() {
    let view = View::new(1);
    let bare = canvas(&view, SEA);
    let still = ship(Rig::Ship, CX, CY);
    let (sea, pieces) = fleet(&mut pictured(), std::slice::from_ref(&still), SEA, 0);
    assert_eq!(sea.pixels(), bare.pixels());
    assert_eq!(pieces.len(), 1);
    // A wake and a fire's glow lie on the water, in the cells, as they do under a painted
    // ship.
    let sailing = ShipDraw {
        wake: true,
        ..still.clone()
    };
    let burning = ShipDraw {
        fx: ShipFx {
            error_ms: Some(60_000),
            ..ShipFx::default()
        },
        ..still
    };
    for draw in [sailing, burning] {
        let (sea, _) = fleet(&mut pictured(), &[draw], SEA, 0);
        let changed = apart(&sea, &bare, 0).1;
        assert!((10..400).contains(&changed), "{changed}");
    }
}

#[test]
fn each_part_has_its_key_and_lies_over_the_parts_and_the_ships_before_it() {
    let mut far = ship(Rig::Ship, CX - fx(40), CY - fx(20));
    far.key = 8;
    far.look.flag = Some(RED);
    far.fx.error_ms = Some(60_000);
    let mut near = ship(Rig::Brig, CX + fx(40), CY + fx(20));
    near.look.flag = Some(RED);
    near.fx.cold = 256;
    // 1.1 s in, the near ship's ice glints.
    let (_, pieces) = fleet(
        &mut pictured(),
        &[near.clone(), far.clone()],
        SEA,
        at(1_100),
    );
    let keys: Vec<((u64, u32), i32)> = pieces.iter().map(|p| (p.key, p.order)).collect();
    assert_eq!(
        keys,
        [
            ((8, HULL), 4),
            ((8, FLAG), 5),
            ((8, FLAMES), 6),
            ((3, HULL), 12),
            ((3, FLAG), 13),
            ((3, GLINT), 15),
        ]
    );
    let view = View::new(1);
    let rest = |draw: &ShipDraw| view.to_screen(draw.x, draw.y).1;
    assert!(pieces[..3].iter().all(|p| p.foot == rest(&far)));
    assert!(pieces[3..].iter().all(|p| p.foot == rest(&near)));
    assert_eq!(
        (HULL >> 28, FLAG >> 28, FLAMES >> 28, GLINT >> 28),
        (1, 2, 3, 4)
    );
}

/// The piece `part` among `pieces`.
fn part(pieces: &[Piece], part: u32) -> &Piece {
    pieces.iter().find(|p| p.key.1 == part).unwrap()
}

#[test]
fn a_ship_that_bobs_sails_and_flies_its_flag_keeps_the_picture_of_its_hull() {
    let mut cache = pictured();
    let mut draw = ship(Rig::Ship, CX, CY);
    draw.look.flag = Some(RED);
    let (_, first) = fleet(&mut cache, std::slice::from_ref(&draw), SEA, 0);
    let mut rows = Vec::new();
    let mut cloths = Vec::new();
    for ms in (200..4_000).step_by(200) {
        draw.x += fx(1);
        let (_, now) = fleet(&mut cache, std::slice::from_ref(&draw), SEA, at(ms));
        let hull = part(&now, HULL);
        assert!(
            Arc::ptr_eq(&hull.picture, &part(&first, HULL).picture),
            "{ms}"
        );
        rows.push(hull.at.1);
        cloths.push(Arc::clone(&part(&now, FLAG).picture));
    }
    rows.sort_unstable();
    rows.dedup();
    assert_eq!(
        rows.len(),
        3,
        "the hull rides a row up and a row down: {rows:?}"
    );
    let moved = part(
        &fleet(&mut cache, std::slice::from_ref(&draw), SEA, 0).1,
        HULL,
    )
    .at
    .0;
    assert!(moved > part(&first, HULL).at.0 + 5, "it sailed: {moved}");
    // The cloth has four poses, and comes back to the picture of each.
    let mut poses = cloths.clone();
    poses.sort_by_key(Arc::as_ptr);
    poses.dedup_by(|a, b| Arc::ptr_eq(a, b));
    assert_eq!(poses.len(), 4);
    assert!(cloths.windows(2).any(|w| w[0] != w[1]));
}

#[test]
fn two_ships_with_the_same_flag_share_its_picture_and_a_hoist_only_moves_it() {
    let mut cache = pictured();
    let mut a = ship(Rig::Ship, CX - fx(40), CY);
    a.look.flag = Some(RED);
    let mut b = ship(Rig::Ship, CX + fx(40), CY);
    (b.look.flag, b.key) = (Some(RED), 7);
    let (_, pieces) = fleet(&mut cache, &[a.clone(), b.clone()], SEA, at(5_000));
    let flags: Vec<&Piece> = pieces.iter().filter(|p| p.key.1 == FLAG).collect();
    assert_eq!(flags.len(), 2);
    // Keys 3 and 7 start in the same pose.
    assert!(Arc::ptr_eq(&flags[0].picture, &flags[1].picture));
    assert_eq!(flags[0].at.1, flags[1].at.1);
    // A flag first shown now starts at the deck and runs up: lower than one long flown.
    let mut c = ship(Rig::Ship, CX, CY);
    c.key = 11;
    fleet(
        &mut cache,
        &[a.clone(), b.clone(), c.clone()],
        SEA,
        at(5_000),
    );
    c.look.flag = Some(RED);
    let (_, pieces) = fleet(&mut cache, &[a, b, c], SEA, at(5_200));
    let row = |key: u64| pieces.iter().find(|p| p.key == (key, FLAG)).unwrap().at.1;
    assert!(row(11) > row(3) + 4, "{} {}", row(11), row(3));
    // A mirrored ship flies its cloth to the other side: another picture.
    let mut cache = pictured();
    let mut left = ship(Rig::Ship, CX, CY);
    (left.look.flag, left.mirror) = (Some(RED), true);
    let (_, mirrored) = fleet(&mut cache, &[left], SEA, at(5_000));
    assert_ne!(part(&mirrored, FLAG).picture, flags[0].picture);
}

#[test]
fn a_hull_is_made_again_only_when_what_it_shows_changes() {
    let mut cache = pictured();
    let mut draw = ship(Rig::Ship, CX, CY);
    let hull = |cache: &mut SpriteCache, draw: &ShipDraw| {
        let (_, pieces) = fleet(cache, std::slice::from_ref(draw), SEA, 0);
        Arc::clone(&part(&pieces, HULL).picture)
    };
    let plain = hull(&mut cache, &draw);
    draw.cable = true;
    let anchored = hull(&mut cache, &draw);
    assert_ne!(plain, anchored);
    draw.fx.frozen_ms = Some(40_000);
    let frosted = hull(&mut cache, &draw);
    assert_ne!(anchored, frosted);
    draw.fx.cold = 256;
    let cold = hull(&mut cache, &draw);
    assert_ne!(frosted, cold);
    assert!(Arc::ptr_eq(&cold, &hull(&mut cache, &draw)));
    // A crystal a step higher that fills no new row is the same picture, and is kept.
    draw.fx.cold = 120;
    let low = hull(&mut cache, &draw);
    draw.fx.cold = 121;
    assert!(Arc::ptr_eq(&low, &hull(&mut cache, &draw)));
    draw.fx.cold = 200;
    assert!(!Arc::ptr_eq(&low, &hull(&mut cache, &draw)));
    // A fire lights the hull, and grows for its first seconds.
    draw.fx = ShipFx {
        error_ms: Some(900),
        ..ShipFx::default()
    };
    let lit = hull(&mut cache, &draw);
    draw.fx.error_ms = Some(60_000);
    let grown = hull(&mut cache, &draw);
    assert_ne!(lit, grown);
    draw.fx.error_ms = Some(90_000);
    assert!(Arc::ptr_eq(&grown, &hull(&mut cache, &draw)));
}

#[test]
fn a_hull_has_room_for_all_that_stands_out_past_its_sprite() {
    // Nothing is cut at the edge of the canvas a hull is painted on: a column and a row of
    // nothing would be left round it there.
    let view = View::new(1);
    for (name, draw) in looks() {
        let mut built = Built::new(
            view.len(crate::world::ship::hull_len(draw.look.rig), 9),
            draw.mirror,
            draw.look.clone(),
        );
        if draw.fx.cold > 0 {
            built.grow_crystal(1);
        }
        let share = draw
            .fx
            .frozen_ms
            .map_or(0, crate::world::frost::frost_share);
        built.frost(share);
        let riding = Riding {
            k: 1,
            share,
            cold: draw.fx.cold,
            pale: false,
            cable: draw.cable,
            fire: draw.fx.error_ms.and_then(fire_age),
            corks: draw.fx.corks,
        };
        hold(&mut built, &view, riding);
        let body = built.body.as_ref().unwrap();
        let (tw, th) = (built.sprite.width(), built.sprite.height());
        let (w, h) = (
            i32::from(body.picture.width),
            i32::from(body.picture.height),
        );
        assert!(
            body.off.0 > -16 && body.off.0 + w < tw + 16,
            "{name}: {:?} {w}",
            body.off
        );
        assert!(
            body.off.1 > -th - 15 && body.off.1 + h < 16,
            "{name}: {:?} {h}",
            body.off
        );
        // And it holds the whole sprite.
        assert!(
            body.off.0 <= built.hull.0 && body.off.0 + w > built.hull.1,
            "{name}"
        );
        assert!(
            body.off.1 < -8 && body.off.1 + h >= 1,
            "{name}: {:?} {h}",
            body.off
        );
    }
}

#[test]
fn the_flames_have_a_picture_for_each_step_and_come_round_to_the_first() {
    let mut cache = pictured();
    let mut draw = ship(Rig::Ship, CX, CY);
    draw.fx.error_ms = Some(60_000);
    let flames = |cache: &mut SpriteCache, draw: &ShipDraw, ms: i32| {
        let (_, pieces) = fleet(cache, std::slice::from_ref(draw), SEA, at(ms));
        part(&pieces, FLAMES).clone()
    };
    let first = flames(&mut cache, &draw, 0);
    let steps: Vec<Piece> = (1..20)
        .map(|n| flames(&mut cache, &draw, n * 200))
        .collect();
    let differ = steps.iter().filter(|p| p.picture != first.picture).count();
    assert!(differ >= 18, "{differ}");
    // Four seconds on the fire is where it was, and so is its picture.
    let again = flames(&mut cache, &draw, 4_000);
    assert!(Arc::ptr_eq(&again.picture, &first.picture));
    assert_eq!(again.at, first.at);
    // The flames stand on the deck: over the sprite's columns, their foot above the water.
    let (_, pieces) = fleet(&mut cache, std::slice::from_ref(&draw), SEA, 0);
    let hull = part(&pieces, HULL);
    let foot = first.at.1 + i32::from(first.picture.height) - 1;
    assert!(
        foot < hull.foot && foot > hull.foot - 12,
        "{foot} {}",
        hull.foot
    );
    assert!(first.at.0 > hull.at.0 - 8 && first.at.0 < hull.at.0 + 16);
    // A fire that grows is made anew, and one that is out is forgotten.
    draw.fx.error_ms = Some(1_000);
    let small = flames(&mut cache, &draw, 0);
    assert!(small.picture.height < first.picture.height);
    assert_eq!(cache.stock.fires.len(), 1);
    draw.fx.error_ms = None;
    let (_, pieces) = fleet(&mut cache, std::slice::from_ref(&draw), SEA, 0);
    assert_eq!(pieces.len(), 1);
    assert_eq!(cache.stock.fires.len(), 0);
    // Before it catches there are no flames yet.
    draw.fx.error_ms = Some(700);
    assert_eq!(fleet(&mut cache, &[draw], SEA, 0).1.len(), 1);
}
