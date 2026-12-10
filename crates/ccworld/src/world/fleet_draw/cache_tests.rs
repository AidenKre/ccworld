//! Tests of the sprite cache: what it keeps from frame to frame and what it rebuilds.

use super::super::canvas::Canvas;
use super::super::dory::Water;
use super::super::fixed::{Fx, fx};
use super::super::geo::{CX, CY, View};
use super::super::ship::{Rig, Sails};
use super::super::sprite::Sprite;
use super::tests::canvas;
use ccworld_term::Rgb;

const SEA: Rgb = Rgb::new(10, 20, 40);
use super::tests::{len_of, paint, ship};
use super::{DrawnShip, ShipDraw, SpriteCache, paint_fleet_cached};

/// Paints `ships` at `t` over the sea through `cache`.
fn paint_cached(
    view: &View,
    ships: &[ShipDraw],
    t: Fx,
    cache: &mut SpriteCache,
) -> (Canvas, Vec<DrawnShip>) {
    let mut c = canvas(view, SEA);
    let boxes = paint_fleet_cached(&mut c, view, &Water::for_view(view), ships, t, cache);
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
