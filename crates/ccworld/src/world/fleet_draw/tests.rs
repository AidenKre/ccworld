use ccworld_term::Rgb;

use super::super::canvas::Canvas;
use super::super::effects::ShipFx;
use super::super::fixed::{Fx, ONE, fx};
use super::super::geo::{CX, CY, View};
use super::super::ship::{Rig, Sails, ShipLook, hull_len, ship_sprite};
use super::super::spotlight::paint_spotlight;
use super::super::sprite::Sprite;
use super::super::weather::{FLAKES_PER_K2, paint_snowfall};
use super::{DrawnShip, ShipDraw, SpriteCache, paint_fleet, paint_fleet_cached};

const SEA: Rgb = Rgb::new(10, 20, 40);

fn look(rig: Rig, seed: u64) -> ShipLook {
    ShipLook {
        rig,
        sails: Sails::Set,
        ports_lit: 128,
        ports_red: false,
        flag: None,
        masthead: Some(Rgb::new(255, 214, 110)),
        seed,
    }
}

fn ship(rig: Rig, x: Fx, y: Fx) -> ShipDraw {
    ShipDraw {
        look: look(rig, 3),
        x,
        y,
        mirror: false,
        wake: false,
        cable: false,
        phase: 0,
        key: 3,
        fx: ShipFx::default(),
    }
}

fn canvas(view: &View, fill: Rgb) -> Canvas {
    let mut c = Canvas::new(view.w, view.h);
    c.rect((0, 0), (view.w - 1, view.h - 1), fill, 256);
    c
}

fn paint(view: &View, ships: &[ShipDraw], t: Fx) -> (Canvas, Vec<DrawnShip>) {
    let mut c = canvas(view, SEA);
    let boxes = paint_fleet(&mut c, view, ships, t);
    (c, boxes)
}

fn luma(p: Rgb) -> i64 {
    (3 * i64::from(p.r) + 6 * i64::from(p.g) + i64::from(p.b)) / 10
}

/// Mean luma of columns `xs` over rows `ys`.
fn mean_luma(c: &Canvas, xs: std::ops::Range<i32>, ys: std::ops::RangeInclusive<i32>) -> i64 {
    let mut sum = 0;
    let mut n = 0;
    for y in ys {
        for x in xs.clone() {
            sum += luma(c.get(x, y).unwrap_or_default());
            n += 1;
        }
    }
    sum / n
}

fn len_of(view: &View, rig: Rig) -> i32 {
    view.len(hull_len(rig), 9)
}

#[test]
fn one_ship_at_the_centre_has_a_box_around_it() {
    for k in [1, 2] {
        let view = View::new(k);
        let s = ship(Rig::Ship, CX, CY);
        let (_, boxes) = paint(&view, &[s], 0);
        let b = boxes[0];
        let (sx, sy) = view.to_screen(CX, CY);
        assert!(b.x0 <= sx && sx <= b.x1, "k={k}: {b:?} around {sx}");
        assert!((b.waterline - sy).abs() <= 1, "k={k}: {b:?} at {sy}");
        let sprite = ship_sprite(len_of(&view, Rig::Ship), &look(Rig::Ship, 3)).sprite;
        assert_eq!(b.x1 - b.x0 + 1, sprite.width());
        assert_eq!(b.waterline - b.top + 1, sprite.height());
        assert!(b.spot.0 > b.x0 && b.spot.0 < b.x1);
        assert_eq!(b.spot.1, b.waterline - view.len(fx(5), 1));
    }
}

#[test]
fn a_mirrored_ship_is_the_flipped_sprite() {
    let view = View::new(2);
    let len = len_of(&view, Rig::Brig);
    let mut s = ship(Rig::Brig, CX, CY);
    s.mirror = true;
    let (c, boxes) = paint(&view, &[s], 0);
    let b = boxes[0];
    let made = ship_sprite(len, &look(Rig::Brig, 3));
    let flipped = made.sprite.flip_h();
    let w = flipped.width();
    let near_light = |x: i32, y: i32| {
        made.lanterns
            .iter()
            .any(|&(lx, ly)| (w - 1 - lx - x).abs() < 8 && (ly - y).abs() < 8)
    };
    let mut seen = 0;
    for y in 0..flipped.height() {
        for x in 0..w {
            let px = flipped.get(x, y);
            if px.is_some() && !near_light(x, y) {
                assert_eq!(c.get(b.x0 + x, b.top + y), px, "{x},{y}");
                seen += 1;
            }
        }
    }
    assert!(seen > 100, "{seen} sprite pixels checked");
}

#[test]
fn boxes_come_back_in_input_order_and_nearer_ships_cover_farther() {
    let view = View::new(2);
    let near = ship(Rig::Ship, CX, CY + fx(2));
    let far = ship(Rig::Sloop, CX + fx(4), CY);
    let (both, boxes) = paint(&view, &[near.clone(), far.clone()], 0);
    assert!(boxes[0].waterline > boxes[1].waterline, "{boxes:?}");
    let (swapped, again) = paint(&view, &[far.clone(), near.clone()], 0);
    assert_eq!(both, swapped, "the order of the input does not matter");
    assert_eq!((again[0], again[1]), (boxes[1], boxes[0]));
    let (alone, _) = paint(&view, std::slice::from_ref(&near), 0);
    let sprite = ship_sprite(len_of(&view, Rig::Ship), &near.look).sprite;
    let b = boxes[0];
    let (mut same, mut total) = (0, 0);
    for y in 0..sprite.height() {
        for x in 0..sprite.width() {
            if sprite.get(x, y).is_some() {
                total += 1;
                same += i32::from(both.get(b.x0 + x, b.top + y) == alone.get(b.x0 + x, b.top + y));
            }
        }
    }
    assert!(
        same * 10 >= total * 9,
        "{same} of {total} pixels show the near ship"
    );
}

/// The brightest gain of one row's mean luma over the rows around the waterline, over `xs`.
fn best_row_gain(calm: &Canvas, wet: &Canvas, xs: std::ops::Range<i32>, wl: i32) -> i64 {
    (wl - 4..=wl + 4)
        .map(|r| mean_luma(wet, xs.clone(), r..=r) - mean_luma(calm, xs.clone(), r..=r))
        .max()
        .unwrap_or(0)
}

/// The first and last columns of the hull's bottom rows, on the canvas.
fn hull_columns(view: &View, rig: Rig, mirror: bool, x0: i32) -> (i32, i32) {
    let sprite = ship_sprite(len_of(view, rig), &look(rig, 3)).sprite;
    let sprite = if mirror { sprite.flip_h() } else { sprite };
    let h = sprite.height();
    let cols: Vec<i32> = (0..sprite.width())
        .filter(|&x| sprite.get(x, h - 1).or(sprite.get(x, h - 2)).is_some())
        .collect();
    (x0 + cols[0], x0 + cols[cols.len() - 1])
}

#[test]
fn a_working_ship_leaves_a_wake_behind_its_stern() {
    for k in [1, 2] {
        let view = View::new(k);
        let mut s = ship(Rig::Ship, CX, CY);
        let (calm, boxes) = paint(&view, &[s.clone()], 0);
        s.wake = true;
        let (wet, _) = paint(&view, &[s], 0);
        let b = boxes[0];
        let xs = b.x0 - view.len(fx(10), 4)..b.x0;
        let gain = best_row_gain(&calm, &wet, xs, b.waterline);
        assert!(
            gain >= 20,
            "k={k}: the wake is {gain} brighter than the sea"
        );
    }
}

#[test]
fn a_mirrored_wake_trails_to_the_right() {
    let view = View::new(2);
    let mut s = ship(Rig::Ship, CX, CY);
    s.mirror = true;
    let (calm, boxes) = paint(&view, &[s.clone()], 0);
    s.wake = true;
    let (wet, _) = paint(&view, &[s], 0);
    let b = boxes[0];
    let (_, stern) = hull_columns(&view, Rig::Ship, true, b.x0);
    let gain = best_row_gain(&calm, &wet, stern + 1..stern + 9, b.waterline);
    assert!(gain >= 20, "{gain}");
    let ahead = best_row_gain(&calm, &wet, b.x0 - 6..b.x0, b.waterline);
    assert!(ahead < 20, "no wake on the bow side: {ahead}");
}

#[test]
fn an_anchored_ship_has_a_cable_ahead_of_the_bow() {
    for (k, mirror) in [(1, false), (2, false), (2, true)] {
        let view = View::new(k);
        let mut s = ship(Rig::Brig, CX, CY);
        s.mirror = mirror;
        let (without, boxes) = paint(&view, &[s.clone()], 0);
        s.cable = true;
        let (with, _) = paint(&view, &[s], 0);
        let b = boxes[0];
        let (first, last) = hull_columns(&view, Rig::Brig, mirror, b.x0);
        let xs = if mirror { 0..first } else { last + 1..view.w };
        let changed = |y: i32| xs.clone().any(|x| with.get(x, y) != without.get(x, y));
        assert!(
            (b.waterline + 1..view.h).any(changed),
            "k={k} mirror={mirror}: no cable below the waterline"
        );
        assert!(
            !(0..b.waterline - 2).any(changed),
            "the cable stays at the waterline"
        );
    }
}

#[test]
fn the_bob_moves_the_ship_by_at_most_k_pixels_in_three_quarters_of_a_second() {
    for k in [1, 2] {
        let view = View::new(k);
        let s = ship(Rig::Ship, CX, CY);
        let top_row = |t: Fx| {
            let (c, _) = paint(&view, std::slice::from_ref(&s), t);
            (0..view.h)
                .find(|&y| (0..view.w).any(|x| c.get(x, y) != Some(SEA)))
                .unwrap_or(0)
        };
        let (a, b) = (top_row(0), top_row(192));
        assert!((1..=k).contains(&(b - a)), "k={k}: rows {a} and {b}");
        let again = paint(&view, std::slice::from_ref(&s), 192).0;
        assert_eq!(again, paint(&view, std::slice::from_ref(&s), 192).0);
        let mut late = s.clone();
        late.phase = 800;
        assert_ne!(paint(&view, &[s], 192).0, paint(&view, &[late], 192).0);
    }
}

#[test]
fn the_masthead_lantern_glows_wider_than_the_stern_lantern() {
    let view = View::new(2);
    let mut plain = ship(Rig::Ship, CX, CY);
    plain.look.masthead = None;
    let (with, _) = paint(&view, &[ship(Rig::Ship, CX, CY)], 0);
    let (without, _) = paint(&view, &[plain], 0);
    assert_ne!(with, without);
}

fn gloom(k: i32) -> (Canvas, View) {
    let view = View::new(k);
    (canvas(&view, Rgb::new(0, 0, 0)), view)
}

#[test]
fn the_spotlight_lights_the_target_and_the_beam_but_not_the_dark_beside_it() {
    for k in [1, 2] {
        let (mut c, view) = gloom(k);
        let (lamp, target) = ((40 * k, 30 * k), (200 * k, 100 * k));
        paint_spotlight(&mut c, &view, lamp, target);
        let mid = (
            i32::midpoint(lamp.0, target.0),
            i32::midpoint(lamp.1, target.1),
        );
        assert!(
            luma(c.get(target.0, target.1).unwrap_or_default()) > 20,
            "k={k} target"
        );
        assert!(
            luma(c.get(mid.0, mid.1).unwrap_or_default()) > 10,
            "k={k} midpoint"
        );
        assert_eq!(c.get(mid.0 + 40, mid.1 - 40), Some(Rgb::new(0, 0, 0)));
        assert_eq!(c.get(target.0 + 40 * k, target.1), Some(Rgb::new(0, 0, 0)));
    }
}

#[test]
fn a_spotlight_on_its_own_lamp_draws_only_the_pool() {
    let (mut c, view) = gloom(2);
    paint_spotlight(&mut c, &view, (100, 100), (100, 100));
    assert_ne!(c.get(100, 100), Some(Rgb::new(0, 0, 0)));
}

/// Percent of the lit pixels of `before` that have a lit pixel just below, a little aside, in `after`.
fn fall_share(before: &Canvas, after: &Canvas) -> usize {
    let dark = Rgb::new(0, 0, 0);
    let lit = |c: &Canvas, x: i32, y: i32| c.get(x, y).is_some_and(|p| p != dark);
    let (mut all, mut moved) = (0, 0);
    for y in 0..before.height() {
        for x in 0..before.width() {
            if lit(before, x, y) {
                all += 1;
                let hit = (1..=30).any(|dy| (-3..=3).any(|dx| lit(after, x + dx, y + dy)));
                moved += usize::from(hit);
            }
        }
    }
    100 * moved / all
}

#[test]
fn the_snow_changes_only_once_every_0_8_s() {
    for k in [1, 2] {
        let (mut a, view) = gloom(k);
        let (mut b, _) = gloom(k);
        let (mut c, _) = gloom(k);
        // 0.8 s is 204.8 in 1/256 s.
        paint_snowfall(&mut a, &view, 0);
        paint_snowfall(&mut b, &view, 204);
        paint_snowfall(&mut c, &view, 205);
        assert_eq!(a, b, "k={k}: still inside the first step");
        assert_ne!(a, c, "k={k}: the second step");
        let lit = a
            .pixels()
            .iter()
            .filter(|p| **p != Rgb::new(0, 0, 0))
            .count();
        let n = usize::try_from(FLAKES_PER_K2 * u32::try_from(k * k).unwrap_or(1)).unwrap_or(0);
        assert_eq!(lit, if k == 1 { 267 } else { 1078 }, "pinned lit pixels");
        assert!(
            (n / 2..=n * 4).contains(&lit),
            "k={k}: {lit} lit pixels for {n} flakes"
        );
        assert!(fall_share(&a, &c) >= 90, "k={k}: flakes move down");
    }
}

#[test]
fn the_snowfall_repeats_for_the_same_time() {
    let (mut a, view) = gloom(1);
    let (mut b, _) = gloom(1);
    paint_snowfall(&mut a, &view, 5 * ONE);
    paint_snowfall(&mut b, &view, 5 * ONE);
    assert_eq!(a, b);
}

/// Three ships, one working, one anchored, one mirrored.
fn three() -> Vec<ShipDraw> {
    let at = |dx: i32, dy: i32| (CX + fx(dx), CY + fx(dy));
    let mut working = ship(Rig::Ship, at(-30, -6).0, at(-30, -6).1);
    working.wake = true;
    let mut anchored = ship(Rig::Brig, at(20, 4).0, at(20, 4).1);
    anchored.cable = true;
    anchored.phase = 300;
    let mut turned = ship(Rig::Sloop, at(-5, 12).0, at(-5, 12).1);
    turned.mirror = true;
    turned.wake = true;
    turned.phase = 900;
    vec![working, anchored, turned]
}

#[test]
fn the_three_ship_scene_is_pinned() {
    let sums: Vec<u64> = [1, 2]
        .into_iter()
        .map(|k| {
            let view = View::new(k);
            paint(&view, &three(), 300).0.checksum()
        })
        .collect();
    assert_eq!(sums, [799_046_401_306_338_260, 1_467_166_937_070_874_268]);
}

#[test]
fn a_mirrored_anchored_ship_with_its_cable_is_pinned() {
    let sums: Vec<u64> = [1, 2]
        .into_iter()
        .map(|k| {
            let mut s = ship(Rig::Brig, CX, CY);
            s.mirror = true;
            s.cable = true;
            s.phase = 300;
            paint(&View::new(k), &[s], 300).0.checksum()
        })
        .collect();
    assert_eq!(
        sums,
        [14_006_706_149_146_850_249, 1_390_367_332_062_357_464]
    );
}

#[test]
fn a_spotlight_aimed_up_and_left_of_the_lamp_is_pinned() {
    let sums: Vec<u64> = [1, 2]
        .into_iter()
        .map(|k| {
            let (mut c, view) = gloom(k);
            paint_spotlight(&mut c, &view, (200 * k, 100 * k), (40 * k, 30 * k));
            c.checksum()
        })
        .collect();
    assert_eq!(
        sums,
        [1_690_510_477_315_272_937, 16_602_941_920_771_331_972]
    );
}

#[test]
fn the_spotlight_scene_is_pinned() {
    let sums: Vec<u64> = [1, 2]
        .into_iter()
        .map(|k| {
            let (mut c, view) = gloom(k);
            paint_spotlight(&mut c, &view, (40 * k, 30 * k), (200 * k, 100 * k));
            // The third snow step, 1.6 to 2.4 s.
            paint_snowfall(&mut c, &view, 600);
            c.checksum()
        })
        .collect();
    assert_eq!(
        sums,
        [17_148_102_912_807_203_064, 16_116_826_466_232_559_508]
    );
}

/// Paints `ships` at `t` over the sea through `cache`.
fn paint_cached(
    view: &View,
    ships: &[ShipDraw],
    t: Fx,
    cache: &mut SpriteCache,
) -> (Canvas, Vec<DrawnShip>) {
    let mut c = canvas(view, SEA);
    let boxes = paint_fleet_cached(&mut c, view, ships, t, cache);
    (c, boxes)
}

#[test]
fn a_cached_fleet_paints_what_a_fresh_one_paints_while_looks_change() {
    let view = View::new(2);
    let a = ship(Rig::Ship, CX - fx(30), CY);
    let b = ship(Rig::Brig, CX + fx(30), CY + fx(10));
    let mut furled = a.clone();
    furled.look.sails = Sails::Furled;
    let mut turned = b.clone();
    turned.mirror = true;
    let mut rerigged = ship(Rig::Sloop, CX, CY + fx(20));
    rerigged.look.rig = Rig::Brig;
    let twin = ship(Rig::Brig, CX - fx(60), CY + fx(10));
    let frames = [
        vec![a.clone(), b.clone()],
        vec![a.clone(), b.clone()],
        vec![furled, turned.clone()],
        vec![rerigged, turned, b.clone(), twin],
        vec![a, b],
    ];
    let mut cache = SpriteCache::default();
    for (n, ships) in frames.iter().enumerate() {
        let t = 100 * i32::try_from(n).unwrap_or(0);
        let cached = paint_cached(&view, ships, t, &mut cache);
        assert!(cached == paint(&view, ships, t), "frame {n}");
        assert_eq!(cache.kept.len(), ships.len(), "frame {n}");
    }
}

#[test]
fn the_cache_keeps_only_what_the_last_frame_used() {
    let view = View::new(1);
    let ships = [
        ship(Rig::Ship, CX, CY),
        ship(Rig::Brig, CX + fx(30), CY),
        ship(Rig::Sloop, CX - fx(30), CY),
    ];
    let mut cache = SpriteCache::default();
    paint_cached(&view, &ships, 0, &mut cache);
    assert_eq!(cache.kept.len(), 3);
    paint_cached(&view, &ships[1..2], 0, &mut cache);
    assert_eq!(cache.kept.len(), 1);
    assert_eq!(cache.kept[0].look.rig, Rig::Brig);
    paint_cached(&view, &[], 0, &mut cache);
    assert!(cache.kept.is_empty());
}

#[test]
fn a_ship_that_looks_the_same_reuses_its_sprite() {
    let view = View::new(1);
    let one = [ship(Rig::Ship, CX, CY)];
    let mut cache = SpriteCache::default();
    let fresh = paint_cached(&view, &one, 0, &mut cache);
    assert_eq!(cache.kept[0].len, len_of(&view, Rig::Ship));
    // A blank sprite in its place shows whether the next frame takes it from the cache.
    cache.kept[0].sprite = Sprite::new(cache.kept[0].sprite.width(), 4);
    let reused = paint_cached(&view, &one, 0, &mut cache);
    assert!(reused.0 != fresh.0, "the blank sprite was used");
    let mut other = one[0].clone();
    other.look.seed = 4;
    let rebuilt = paint_cached(&view, std::slice::from_ref(&other), 0, &mut cache);
    assert!(
        rebuilt == paint(&view, &[other], 0),
        "a new look is built afresh"
    );
}
