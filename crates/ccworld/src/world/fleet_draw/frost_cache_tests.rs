//! Tests of the frosted sprite a frozen ship keeps while its share of frost stays the same.

use ccworld_term::Rgb;

use super::super::canvas::{BLOCK_CELLS, Canvas, Seen};
use super::super::dory::Water;
use super::super::effects::ShipFx;
use super::super::fixed::{Fx, fx};
use super::super::frost::{FREEZE_MS, frost_share};
use super::super::geo::{CX, CY, View};
use super::super::ship::{Rig, Sails, ShipLook};
use super::super::sprite::Sprite;
use super::built::{Built, layer_of};
use super::{ShipDraw, SpriteCache, paint_fleet, paint_fleet_cached};

fn frozen(ms: Option<u64>) -> ShipDraw {
    ShipDraw {
        look: ShipLook {
            rig: Rig::Ship,
            sails: Sails::Set,
            ports_lit: 128,
            ports_red: false,
            flag: None,
            masthead: None,
            seed: 3,
        },
        x: CX,
        y: CY + fx(5),
        mirror: false,
        wake: false,
        cable: false,
        phase: 0,
        key: 3,
        fx: ShipFx {
            frozen_ms: ms,
            ..ShipFx::default()
        },
    }
}

fn paint(view: &View, ship: &ShipDraw, t: Fx, cache: Option<&mut SpriteCache>) -> Canvas {
    let mut c = Canvas::new(view.w, view.h);
    c.rect((0, 0), (view.w - 1, view.h - 1), Rgb::new(10, 20, 40), 256);
    match cache {
        Some(cache) => paint_fleet_cached(
            &mut c,
            view,
            &Water::for_view(view),
            std::slice::from_ref(ship),
            t,
            cache,
        ),
        None => paint_fleet(&mut c, view, std::slice::from_ref(ship), t),
    };
    c
}

#[test]
fn a_frozen_ship_keeps_its_frosted_sprite_while_the_share_is_the_same() {
    let view = View::new(1);
    let ship = frozen(Some(FREEZE_MS));
    let mut cache = SpriteCache::default();
    let first = paint(&view, &ship, 0, Some(&mut cache));
    assert_eq!(first, paint(&view, &ship, 0, None));
    let kept = cache.kept[0].frosted.as_ref().map(|(s, ..)| *s);
    assert_eq!(kept, Some(frost_share(FREEZE_MS)));
    // A blank sprite in its place shows whether the next frame takes it from the cache.
    let blank = Sprite::new(cache.kept[0].sprite.width(), 4);
    let runs = layer_of(&blank);
    cache.kept[0].frosted = Some((frost_share(FREEZE_MS), blank, runs));
    let reused = paint(&view, &ship, 0, Some(&mut cache));
    assert_ne!(reused, first, "the blank sprite was used");
}

#[test]
fn a_new_share_of_frost_is_frosted_afresh() {
    let view = View::new(1);
    let mut cache = SpriteCache::default();
    for ms in [FREEZE_MS / 2, FREEZE_MS / 2 + 400, FREEZE_MS] {
        let ship = frozen(Some(ms));
        let cached = paint(&view, &ship, 0, Some(&mut cache));
        assert_eq!(cached, paint(&view, &ship, 0, None), "{ms} ms");
        let kept = cache.kept[0].frosted.as_ref().map(|(s, ..)| *s);
        assert_eq!(kept, Some(frost_share(ms)), "{ms} ms");
    }
}

#[test]
fn a_thawed_ship_is_drawn_from_its_plain_sprite() {
    let view = View::new(1);
    let mut cache = SpriteCache::default();
    paint(&view, &frozen(Some(FREEZE_MS)), 0, Some(&mut cache));
    let plain = frozen(None);
    let thawed = paint(&view, &plain, 0, Some(&mut cache));
    assert_eq!(thawed, paint(&view, &plain, 0, None));
}

/// A tracked canvas of the given size made equal to a black base, with its changes taken, and
/// what a reader needs to ask for the changes after that.
fn settled(w: i32, h: i32) -> (Canvas, Option<Seen>) {
    let mut base = Canvas::new(w, h);
    assert!(base.copy_from(&Canvas::new(w, h)));
    let mut c = Canvas::new(w, h);
    c.track();
    assert!(c.copy_from(&base));
    assert!(c.copy_from(&base));
    let seen = c.take_changes();
    (c, seen)
}

/// The (row of cells, block) pairs `c` reports as changed to a reader that was told `seen`.
fn changed_blocks(c: &Canvas, seen: Option<Seen>) -> Vec<(usize, usize)> {
    let changes = c.changes(seen).unwrap();
    let blocks = usize::try_from(c.width())
        .unwrap()
        .div_ceil(2 * BLOCK_CELLS);
    let rows = usize::try_from(c.height()).unwrap().div_ceil(4);
    let mut found = Vec::new();
    for row in 0..rows {
        for block in 0..blocks {
            if changes.block(row, block) {
                found.push((row, block));
            }
        }
    }
    found
}

#[test]
fn laying_the_runs_of_a_ship_equals_pasting_its_sprite() {
    for (mirror, share) in [(false, 0), (true, 0), (false, 140), (true, 140)] {
        let mut built = Built::new(15, mirror, frozen(None).look);
        built.frost(share);
        let sprite = built.sprite_at(share);
        for at in [(3, 2), (-5, 4), (50, 1), (40, 30)] {
            let ((mut pasted, seen_p), (mut laid, seen_l)) = (settled(60, 36), settled(60, 36));
            pasted.paste(sprite.pixels(), sprite.width(), at);
            laid.lay(built.layer_at(share), at);
            assert_eq!(laid, pasted, "mirror {mirror} share {share} at {at:?}");
            let (got, want) = (
                changed_blocks(&laid, seen_l),
                changed_blocks(&pasted, seen_p),
            );
            assert!(at != (3, 2) || !want.is_empty());
            assert_eq!(got, want, "mirror {mirror} share {share} at {at:?}");
        }
        let painted = sprite.pixels().iter().flatten().count();
        assert!(painted > 50, "the sprite has pixels to compare");
    }
}

#[test]
fn a_crystal_is_grown_for_the_view_scale_asked_and_kept_for_the_same_one() {
    let mut built = Built::new(15, false, frozen(None).look);
    assert!(built.crystal().is_none());
    built.grow_crystal(1);
    let small = built.crystal().cloned().unwrap();
    assert_eq!(Some(&small), built.crystal());
    built.grow_crystal(1);
    assert_eq!(Some(&small), built.crystal());
    built.grow_crystal(2);
    let big = built.crystal().unwrap();
    assert_ne!(big, &small);
    assert!(
        big.reach((0, 0)).x1 - big.reach((0, 0)).x0
            > small.reach((0, 0)).x1 - small.reach((0, 0)).x0
    );
}
