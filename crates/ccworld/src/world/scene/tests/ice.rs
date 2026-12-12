//! The scene's sea ice: where it sits among the layers, what it costs, and the thaw.

use super::super::super::geo::LandMask;
use super::super::super::ice::{ICE_FULL, ice_layer};
use super::super::super::snowfall::Snow;
use super::super::{Scene, SceneInput, thaw_kept};
use super::{snow_at, two_ships};

fn iced(t_ms: u64, ice: u16) -> SceneInput<'static> {
    SceneInput {
        t_ms,
        ships: &[],
        spotlight: None,
        alarm: false,
        ice,
    }
}

/// The share shown after a frame at `t_ms` with `ice`.
fn shown_at(scene: &mut Scene, t_ms: u64, ice: u16) -> u16 {
    scene.paint(&iced(t_ms, ice));
    scene.ice_shown()
}

#[test]
fn the_ice_lies_over_the_sea_and_under_the_land_and_ships() {
    let mut bare = Scene::new(1);
    bare.set_snow(Snow::Off);
    let view = *bare.view();
    let mask = LandMask::new(&view);
    let ships = two_ships(&view);
    let input = |ice| SceneInput {
        ships: &ships,
        ..iced(0, ice)
    };
    let open = bare.paint(&input(0)).0.clone();
    let mut scene = Scene::new(1);
    scene.set_snow(Snow::Off);
    let frozen = scene.paint(&input(ICE_FULL)).0.clone();
    let layer = ice_layer(&view, &mask, ICE_FULL);
    let (mut covered, mut sea) = (0, 0);
    for y in 0..view.h {
        for x in 0..view.w {
            let (p, q) = (open.get(x, y), frozen.get(x, y));
            if mask.is_land(x, y) || y <= view.hz {
                assert_eq!(p, q, "{x},{y}: land and sky are untouched");
            } else if let Some(ice) = layer[usize::try_from(y * view.w + x).unwrap_or(0)] {
                sea += 1;
                covered += usize::from(q == Some(ice));
            }
        }
    }
    // The ships and the harbour's works cover a little of the ice.
    assert!(covered * 10 > sea * 9, "{covered} of {sea}");
    // A ship at (60, 140) k = 1 sits in the left ice and is drawn over it.
    let mut bare_scene = Scene::new(1);
    bare_scene.set_snow(Snow::Off);
    let bare_ice = bare_scene.paint(&iced(0, ICE_FULL)).0.clone();
    let hull = frozen
        .pixels()
        .iter()
        .zip(bare_ice.pixels())
        .zip(open.pixels());
    let on_top = hull.filter(|((f, b), o)| f != b && f == o).count();
    assert!(on_top > 20, "{on_top} ship pixels over the ice");
}

#[test]
fn iced_pixels_hold_still_as_the_sea_steps_under_open_water() {
    let mut scene = Scene::new(1);
    let view = *scene.view();
    let layer = ice_layer(&view, &LandMask::new(&view), 600);
    let before = scene.paint(&iced(3_800, 600)).0.clone();
    let after = scene.paint(&iced(4_000, 600)).0.clone();
    let snow = |t_ms: u64| snow_at(&view, t_ms);
    let (s0, s1) = (snow(3_800), snow(4_000));
    let mut open_changed = 0;
    for (i, (p, q)) in before.pixels().iter().zip(after.pixels()).enumerate() {
        if s0[i] || s1[i] {
            continue;
        }
        if layer[i].is_some() {
            assert_eq!(p, q, "iced pixel {i} changed");
        } else {
            open_changed += usize::from(p != q);
        }
    }
    assert!(
        open_changed > 100,
        "the open sea still steps: {open_changed}"
    );
}

#[test]
fn a_steady_share_builds_the_ice_once() {
    let mut scene = Scene::new(1);
    for i in 0..50 {
        scene.paint(&iced(i * 200, 600));
    }
    assert_eq!(scene.ice_builds(), 1);
    assert_eq!(scene.ice_shown(), 600);
    let mut none = Scene::new(1);
    none.paint(&iced(0, 0));
    assert_eq!((none.ice_builds(), none.ice_shown()), (0, 0));
}

#[test]
fn a_big_drop_thaws_in_ten_steps_over_four_seconds() {
    let mut scene = Scene::new(1);
    assert_eq!(shown_at(&mut scene, 0, 900), 900);
    let builds = scene.ice_builds();
    let steps: Vec<u16> = (0..=10).map(|i| shown_at(&mut scene, i * 400, 0)).collect();
    assert_eq!(steps, [900, 810, 720, 630, 540, 450, 360, 270, 180, 90, 0]);
    assert_eq!(scene.ice_builds() - builds, 10);
    assert_eq!(shown_at(&mut scene, 4_200, 0), 0);
    assert_eq!(scene.ice_builds() - builds, 10, "nothing after the thaw");
}

#[test]
fn a_thaw_holds_between_its_steps() {
    let mut scene = Scene::new(1);
    shown_at(&mut scene, 1_000, 900);
    shown_at(&mut scene, 1_000, 0);
    assert_eq!(shown_at(&mut scene, 1_399, 0), 900);
    assert_eq!(shown_at(&mut scene, 1_400, 0), 810);
    assert_eq!(shown_at(&mut scene, 4_999, 0), 90, "not yet at 3.6 s");
    assert_eq!(shown_at(&mut scene, 5_000, 0), 0);
}

#[test]
fn a_small_drop_and_any_rise_snap() {
    let mut scene = Scene::new(1);
    assert_eq!(shown_at(&mut scene, 0, 900), 900);
    assert_eq!(shown_at(&mut scene, 0, 850), 850, "a 5 point drop");
    assert_eq!(shown_at(&mut scene, 0, 751), 751, "just under 10 points");
    assert_eq!(shown_at(&mut scene, 0, 651), 751, "exactly 10 points thaws");
    let mut rising = Scene::new(1);
    assert_eq!(shown_at(&mut rising, 0, 300), 300);
    assert_eq!(
        shown_at(&mut rising, 200, 2_000),
        ICE_FULL,
        "past full is full"
    );
}

#[test]
fn a_rise_during_a_thaw_cancels_it_and_snaps() {
    let mut scene = Scene::new(1);
    shown_at(&mut scene, 0, 900);
    shown_at(&mut scene, 0, 0);
    assert_eq!(shown_at(&mut scene, 1_000, 0), 720);
    assert_eq!(shown_at(&mut scene, 1_000, 800), 800);
    assert_eq!(shown_at(&mut scene, 3_000, 800), 800, "the thaw is over");
}

#[test]
fn a_new_fall_during_a_thaw_thaws_on_from_where_the_ice_is() {
    let mut scene = Scene::new(1);
    shown_at(&mut scene, 0, 900);
    shown_at(&mut scene, 0, 500);
    assert_eq!(shown_at(&mut scene, 2_000, 500), 700);
    assert_eq!(shown_at(&mut scene, 2_000, 100), 700, "a new thaw from 700");
    assert_eq!(shown_at(&mut scene, 2_400, 100), 640);
    assert_eq!(shown_at(&mut scene, 6_000, 100), 100);
    // A new target only a little below what is shown snaps to it.
    shown_at(&mut scene, 6_000, 900);
    shown_at(&mut scene, 6_000, 0);
    assert_eq!(shown_at(&mut scene, 6_400, 0), 810);
    assert_eq!(shown_at(&mut scene, 6_400, 750), 750);
}

#[test]
fn a_thaw_strews_floes_that_thin_out_as_it_goes() {
    let mut scene = Scene::new(1);
    let mut bare = Scene::new(1);
    shown_at(&mut scene, 0, ICE_FULL);
    shown_at(&mut scene, 0, 0);
    let mut differs = |t_ms: u64| {
        let open = bare.paint(&iced(t_ms, 0)).0.clone();
        let thawing = scene.paint(&iced(t_ms, 0)).0;
        let pairs = thawing.pixels().iter().zip(open.pixels());
        pairs.filter(|(p, q)| p != q).count()
    };
    let (early, late, done) = (differs(400), differs(3_600), differs(4_000));
    assert!(early > late && late > done, "{early} {late} {done}");
    assert_eq!(done, 0, "nothing is left after the thaw");
}

#[test]
fn a_thaw_keeps_a_tenth_fewer_floes_each_step() {
    let kept: Vec<u16> = (0..=11).map(thaw_kept).collect();
    assert_eq!(kept, [256, 230, 204, 179, 153, 128, 102, 76, 51, 25, 0, 0]);
}
