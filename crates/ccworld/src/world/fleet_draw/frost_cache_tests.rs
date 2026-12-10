//! Tests of the frosted sprite a frozen ship keeps while its share of frost stays the same.

use ccworld_term::Rgb;

use super::super::canvas::Canvas;
use super::super::dory::Water;
use super::super::effects::ShipFx;
use super::super::fixed::{Fx, fx};
use super::super::frost::{FREEZE_MS, frost_share};
use super::super::geo::{CX, CY, View};
use super::super::ship::{Rig, Sails, ShipLook};
use super::super::sprite::Sprite;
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
    let kept = cache.kept[0].frosted.as_ref().map(|(s, _)| *s);
    assert_eq!(kept, Some(frost_share(FREEZE_MS)));
    // A blank sprite in its place shows whether the next frame takes it from the cache.
    let blank = Sprite::new(cache.kept[0].sprite.width(), 4);
    cache.kept[0].frosted = Some((frost_share(FREEZE_MS), blank));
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
        let kept = cache.kept[0].frosted.as_ref().map(|(s, _)| *s);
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
