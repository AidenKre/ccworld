use ccworld_term::Rgb;

use super::super::canvas::Canvas;
use super::super::effects::ShipFx;
use super::super::fleet_draw::{ShipDraw, paint_fleet};
use super::super::geo::View;
use super::super::ship::{Rig, Sails, ShipLook, ShipSprite, ship_sprite};
use super::{SWEEP_HOLD_MS, SWEEP_MS, swept_look};

const AMBER: Rgb = Rgb::new(255, 196, 92);
const RED: Rgb = Rgb::new(230, 60, 50);
const OFF: Rgb = Rgb::new(26, 16, 12);

fn look() -> ShipLook {
    ShipLook {
        rig: Rig::Ship,
        sails: Sails::Set,
        ports_lit: 100,
        ports_red: false,
        flag: None,
        masthead: None,
        seed: 7,
    }
}

fn fx(ms: Option<u64>, pre_lit: u16) -> ShipFx {
    ShipFx {
        compacted_ms: ms,
        pre_lit,
        ..ShipFx::default()
    }
}

fn lit_at(ms: u64, pre_lit: u16) -> u16 {
    swept_look(&look(), &fx(Some(ms), pre_lit)).ports_lit
}

fn count(s: &ShipSprite, c: Rgb) -> usize {
    s.sprite.pixels().iter().filter(|&&p| p == Some(c)).count()
}

#[test]
fn the_lit_share_shrinks_linearly_to_dark_then_holds() {
    assert_eq!(lit_at(0, 256), 256);
    assert_eq!(lit_at(400, 256), 128);
    assert_eq!(lit_at(200, 200), 150);
    assert_eq!(lit_at(799, 256), 0);
    assert_eq!(lit_at(SWEEP_MS, 256), 0);
    assert_eq!(lit_at(SWEEP_MS + SWEEP_HOLD_MS - 1, 256), 0);
}

#[test]
fn after_the_hold_and_without_a_compaction_the_look_is_its_own() {
    let own = look();
    let end = SWEEP_MS + SWEEP_HOLD_MS;
    assert_eq!(swept_look(&own, &fx(Some(end), 256)), own);
    assert_eq!(swept_look(&own, &fx(Some(5_000), 256)), own);
    assert_eq!(swept_look(&own, &fx(None, 256)), own);
}

#[test]
fn only_a_red_hot_hold_sweeps_red() {
    let red = |ms: u64, pre: u16| swept_look(&look(), &fx(Some(ms), pre)).ports_red;
    assert!(red(0, 230) && red(900, 230) && red(0, 256));
    assert!(!red(0, 229) && !red(900, 229));
    let own = ShipLook {
        ports_red: true,
        ..look()
    };
    assert!(swept_look(&own, &fx(Some(1_000), 10)).ports_red);
}

#[test]
fn the_sweep_changes_only_the_ports() {
    let swept = swept_look(&look(), &fx(Some(100), 256));
    let same = ShipLook {
        ports_lit: 100,
        ports_red: false,
        ..swept
    };
    assert_eq!(same, look());
}

#[test]
fn the_bow_most_lit_port_goes_dark_first() {
    let half = ship_sprite(30, &swept_look(&look(), &fx(Some(400), 256)));
    let all = ship_sprite(30, &swept_look(&look(), &fx(Some(0), 256)));
    let xs = |s: &ShipSprite, c: Rgb| -> Vec<i32> {
        (0..s.sprite.width())
            .filter(|&x| (0..s.sprite.height()).any(|y| s.sprite.get(x, y) == Some(c)))
            .collect()
    };
    let (lit, dark) = (xs(&half, RED), xs(&half, OFF));
    assert!(!lit.is_empty() && !dark.is_empty());
    assert!(lit.iter().max() < dark.iter().min());
    assert_eq!(count(&half, RED), count(&all, RED).div_ceil(2));
    assert_eq!(count(&half, AMBER), 0);
}

#[test]
fn the_ship_stays_where_it_is_through_the_sweep() {
    let view = View::new(2);
    let (x, y) = view.to_world(180, 190);
    let draw = |ms: Option<u64>| ShipDraw {
        look: look(),
        x,
        y,
        mirror: false,
        wake: false,
        cable: false,
        phase: 0,
        key: 1,
        fx: fx(ms, 256),
    };
    let boxes = |ms: Option<u64>| {
        let mut c = Canvas::new(view.w, view.h);
        paint_fleet(&mut c, &view, &[draw(ms)], 0)
    };
    let rest = boxes(None);
    for ms in [0, 400, 850, 1_000] {
        assert_eq!(boxes(Some(ms)), rest, "{ms} ms");
    }
}
