mod base;
mod delta;
mod ice;
mod packed;
mod pictures;
mod skip;
mod water;

use std::cell::RefCell;
use std::rc::Rc;

use ccworld_term::Rgb;

use super::super::backdrop::{paint_skerries, paint_sky_and_sea};
use super::super::canvas::Canvas;
use super::super::effects::ShipFx;
use super::super::fixed::{CLOCK_WRAP_MS, Fx, fx};
use super::super::fleet_draw::{ShipDraw, paint_fleet};
use super::super::geo::{LandMask, View};
use super::super::mark::{Mark, Marks, Part};
use super::super::ship::{Rig, Sails, ShipLook};
use super::super::shore::{paint_harbour, paint_snow};
use super::super::snowfall::{Snow, Snowfall};
use super::super::things::{paint_lamp, paint_things};
use super::{SEA_STEP_S, Scene, SceneInput};

/// The clock's period in milliseconds.
const PERIOD_MS: u64 = CLOCK_WRAP_MS;
/// The clock's period in seconds.
const PERIOD_S: u64 = PERIOD_MS / 1000;
/// The sea's step in milliseconds.
const SEA_STEP_MS: u64 = SEA_STEP_S * 1000;

fn look(rig: Rig, seed: u64) -> ShipLook {
    ShipLook {
        rig,
        sails: Sails::Half,
        ports_lit: 128,
        ports_red: false,
        flag: None,
        masthead: Some(Rgb::new(255, 214, 110)),
        seed,
    }
}

/// A ship whose waterline is at screen pixel `at`.
fn ship_at(view: &View, at: (i32, i32), rig: Rig, seed: u64) -> ShipDraw {
    let (x, y) = view.to_world(at.0, at.1);
    ShipDraw {
        look: look(rig, seed),
        x,
        y,
        mirror: false,
        wake: true,
        cable: false,
        phase: 0,
        key: seed,
        fx: ShipFx::default(),
    }
}

/// Two ships on open sea, south of the island.
fn two_ships(view: &View) -> Vec<ShipDraw> {
    let k = view.k;
    vec![
        ship_at(view, (60 * k, 140 * k), Rig::Ship, 1),
        ship_at(view, (200 * k, 136 * k), Rig::Brig, 2),
    ]
}

fn input(t_ms: u64, ships: &[ShipDraw]) -> SceneInput<'_> {
    SceneInput {
        t_ms,
        ships,
        spotlight: None,
        alarm: false,
        ice: 0,
    }
}

/// The frame at `t_ms` with no ships, spotlight or alarm.
fn quiet(scene: &mut Scene, t_ms: u64) -> Canvas {
    scene.paint(&input(t_ms, &[])).0.clone()
}

/// Indices of the pixels where `a` and `b` differ.
fn changed(a: &Canvas, b: &Canvas) -> Vec<usize> {
    let pairs = a.pixels().iter().zip(b.pixels());
    pairs
        .enumerate()
        .filter(|(_, (p, q))| p != q)
        .map(|(i, _)| i)
        .collect()
}

/// Whether pixel `i` is touched by the snowfall at `t_ms`, on a black canvas.
fn snow_at(view: &View, t_ms: u64) -> Vec<bool> {
    let black = Canvas::new(view.w, view.h);
    let mut c = black.clone();
    Snowfall::new(view, Snow::Normal).paint(&mut c, t_ms);
    c.pixels()
        .iter()
        .zip(black.pixels())
        .map(|(p, q)| p != q)
        .collect()
}

fn luma(p: Rgb) -> i32 {
    (3 * i32::from(p.r) + 6 * i32::from(p.g) + i32::from(p.b)) / 10
}

#[test]
fn a_quiet_frame_at_time_zero_is_every_layer_painted_in_art_order() {
    let view = View::new(1);
    let mask = LandMask::new(&view);
    let mut want = Canvas::new(view.w, view.h);
    paint_sky_and_sea(&mut want, &view, 0);
    paint_snow(&mut want, &view, &mask);
    paint_skerries(&mut want, &view, &mask);
    paint_harbour(&mut want, &view, &mask);
    let lamp = paint_things(&mut want, &view, &mask);
    crate::world::things::racks::Rack::new(&view).lay(&mut want);
    paint_lamp(&mut want, &view, lamp, false, 0);
    Snowfall::new(&view, Snow::Normal).paint(&mut want, 0);

    let mut scene = Scene::new(1);
    assert_eq!(scene.lamp(), lamp);
    assert_eq!(*scene.view(), view);
    let got = quiet(&mut scene, 0);
    assert_eq!(got.checksum(), want.checksum());
    let land = (0..view.w)
        .find(|&x| mask.is_land(x, 100))
        .map_or((0, 0), |x| (x + 3, 100));
    for (x, y) in [(10, 10), lamp, land, (view.w / 2, view.bottom - 1)] {
        assert_eq!(got.get(x, y), want.get(x, y), "pixel {x},{y}");
    }
}

#[test]
fn the_scene_view_is_the_view_of_its_size() {
    assert_eq!(*Scene::new(2).view(), View::new(2));
    assert_eq!(Scene::new(2).sea_layer().width(), View::new(2).w);
}

#[test]
fn the_sea_steps_every_four_seconds_a_whole_number_of_times_a_clock_period() {
    assert_eq!(SEA_STEP_S, 4);
    assert_eq!(PERIOD_S % SEA_STEP_S, 0);
}

#[test]
fn the_sea_layer_holds_for_a_step_and_frames_within_it_differ_only_in_snow() {
    let mut scene = Scene::new(1);
    let view = *scene.view();
    let early = quiet(&mut scene, 200);
    let sea_early = scene.sea_layer().clone();
    let late = quiet(&mut scene, 3_800);
    assert_eq!(scene.sea_layer().checksum(), sea_early.checksum());
    let (snow_a, snow_b) = (snow_at(&view, 200), snow_at(&view, 3_800));
    let diff = changed(&early, &late);
    assert!(!diff.is_empty(), "the snow moves within a step");
    for i in diff {
        assert!(snow_a[i] || snow_b[i], "pixel {i} changed outside the snow");
    }
    quiet(&mut scene, 4_200);
    assert_ne!(scene.sea_layer().checksum(), sea_early.checksum());
}

#[test]
fn the_sea_layer_matches_the_backdrop_at_the_start_of_its_step() {
    let mut scene = Scene::new(1);
    let view = *scene.view();
    quiet(&mut scene, 7_400);
    let mut want = Canvas::new(view.w, view.h);
    paint_sky_and_sea(&mut want, &view, fx(4));
    assert_eq!(scene.sea_layer().checksum(), want.checksum());
}

#[test]
fn the_sea_repaints_when_the_step_turns_and_not_within_it() {
    let mut scene = Scene::new(1);
    let mut sums = Vec::new();
    for t_ms in [3_999, 4_000, 4_001, 5_000, 6_000, 7_999] {
        quiet(&mut scene, t_ms);
        sums.push(scene.sea_layer().checksum());
    }
    let repaints = sums.windows(2).filter(|w| w[0] != w[1]).count();
    assert_eq!(repaints, 1);
    assert_ne!(sums[0], sums[1], "3999 -> 4000 repaints");
}

#[test]
fn the_spotlight_lights_the_chosen_ship_and_a_bad_index_is_ignored() {
    let mut scene = Scene::new(1);
    let ships = two_ships(scene.view());
    let (dark, drawn) = {
        let (c, d) = scene.paint(&input(3_000, &ships));
        (c.clone(), d)
    };
    let mut lit_input = input(3_000, &ships);
    lit_input.spotlight = Some(1);
    let lit = scene.paint(&lit_input).0.clone();
    let (x, y) = drawn[1].spot;
    let brighter = |c: &Canvas| luma(c.get(x, y).unwrap_or_default());
    assert!(brighter(&lit) > brighter(&dark) + 10);

    lit_input.spotlight = Some(2);
    let ignored = scene.paint(&lit_input).0.clone();
    assert_eq!(ignored.checksum(), dark.checksum());
}

/// The brightest pixel of the lantern, one pixel either side of the lamp at k = 1.
fn brightest_near_lamp(c: &Canvas, lamp: (i32, i32)) -> Rgb {
    let mut best = Rgb::default();
    for y in lamp.1 - 1..=lamp.1 + 1 {
        for x in lamp.0 - 1..=lamp.0 + 1 {
            let p = c.get(x, y).unwrap_or_default();
            if luma(p) > luma(best) {
                best = p;
            }
        }
    }
    best
}

#[test]
fn the_alarm_turns_the_lamp_red() {
    let red = |p: Rgb| u16::from(p.r) > 2 * u16::from(p.g) && u16::from(p.r) > 2 * u16::from(p.b);
    let mut scene = Scene::new(1);
    let lamp = scene.lamp();
    let calm = quiet(&mut scene, 2_000);
    assert!(!red(brightest_near_lamp(&calm, lamp)));
    let mut alarm = input(2_000, &[]);
    alarm.alarm = true;
    let alarmed = scene.paint(&alarm).0.clone();
    let p = brightest_near_lamp(&alarmed, lamp);
    assert!(red(p), "{p:?}");
}

#[test]
fn the_ships_come_back_as_paint_fleet_draws_them() {
    for k in [1, 2] {
        let mut scene = Scene::new(k);
        let view = *scene.view();
        let ships = two_ships(&view);
        for t_ms in [0, 1_300, 2_600] {
            let mut alone = Canvas::new(view.w, view.h);
            let want = paint_fleet(&mut alone, &view, &ships, scene_t(t_ms));
            assert_eq!(scene.paint(&input(t_ms, &ships)).1, want, "k {k} t {t_ms}");
        }
    }
}

#[test]
fn the_scene_clock_wraps_at_the_named_wrap() {
    assert_eq!(PERIOD_MS, super::super::fixed::CLOCK_WRAP_MS);
}

/// The scene's time in 1/256 s for `t_ms` well inside the first period.
fn scene_t(t_ms: u64) -> Fx {
    Fx::try_from(t_ms * 256 / 1000).unwrap_or(0)
}

#[test]
fn every_moving_layer_comes_back_to_where_it_was_after_one_period() {
    let period = fx(i32::try_from(PERIOD_S).unwrap_or(0));
    for k in [1, 2] {
        let view = View::new(k);
        let sea = |t: Fx| {
            let mut c = Canvas::new(view.w, view.h);
            paint_sky_and_sea(&mut c, &view, t);
            c.checksum()
        };
        assert_eq!(sea(period + fx(5)), sea(fx(5)), "sea k {k}");
        let ships = two_ships(&view);
        let fleet = |t: Fx| {
            let mut c = Canvas::new(view.w, view.h);
            paint_fleet(&mut c, &view, &ships, t);
            c.checksum()
        };
        assert_eq!(fleet(period + 77), fleet(77), "fleet k {k}");
        let lamp = |t: Fx| {
            let mut c = Canvas::new(view.w, view.h);
            paint_lamp(&mut c, &view, (view.w / 2, view.h / 2), true, t);
            c.checksum()
        };
        assert_eq!(lamp(period + 77), lamp(77), "lamp k {k}");
    }
}

/// Pixels that change from the frame at `t_ms` to the one a sea step later, leaving out any
/// pixel the snowfall touches at either time (snow moves every flake at every step).
fn step_outside_snow(scene: &mut Scene, ships: &[ShipDraw], t_ms: u64) -> usize {
    let view = *scene.view();
    let mut frame = |t_ms: u64| {
        let mut i = input(t_ms, ships);
        i.alarm = true;
        i.spotlight = Some(0);
        scene.paint(&i).0.clone()
    };
    let (a, b) = (frame(t_ms), frame(t_ms + SEA_STEP_MS));
    let (snow_a, snow_b) = (snow_at(&view, t_ms), snow_at(&view, t_ms + SEA_STEP_MS));
    changed(&a, &b)
        .into_iter()
        .filter(|&i| !snow_a[i] && !snow_b[i])
        .count()
}

#[test]
fn the_step_across_the_clock_wrap_is_no_bigger_than_an_ordinary_one() {
    let mut scene = Scene::new(1);
    let ships = two_ships(scene.view());
    // Seconds spread over the aurora's 1608 s and the beam's 8 s, so the steps sample
    // every phase of the moving layers.
    let ordinary = (0..40)
        .map(|j| step_outside_snow(&mut scene, &ships, (1 + 41 * j) * 1_000))
        .max()
        .unwrap_or(0);
    // The hour, where a clock wrapped every 3600 s would make the swell and aurora jump.
    let hour = step_outside_snow(&mut scene, &ships, 3_599_000);
    let wrap = step_outside_snow(&mut scene, &ships, PERIOD_MS - SEA_STEP_MS);
    assert!(hour <= ordinary, "hour {hour} > {ordinary}");
    assert!(wrap <= ordinary, "wrap {wrap} > {ordinary}");
}

#[test]
fn the_clock_wraps_exactly_once_a_period() {
    let mut scene = Scene::new(1);
    // The drifting snow runs on the app's own time and does not wrap with the scene's clock.
    scene.set_snow(Snow::Off);
    let ships = two_ships(scene.view());
    let first = scene.paint(&input(1_500, &ships)).0.clone();
    let later = scene.paint(&input(PERIOD_MS * 3 + 1_500, &ships)).0.clone();
    assert_eq!(first.checksum(), later.checksum());
}

/// The beam's end after painting `ships` at `t_ms` with the spotlight on `lit`.
fn beam_at(
    scene: &mut Scene,
    ships: &[ShipDraw],
    t_ms: u64,
    lit: Option<usize>,
) -> Option<(i32, i32)> {
    let mut i = input(t_ms, ships);
    i.spotlight = lit;
    scene.paint(&i);
    scene.beam_end()
}

#[test]
fn the_beam_glides_from_one_blocked_ship_to_the_next_and_goes_out_with_none() {
    let mut scene = Scene::new(1);
    let ships = two_ships(scene.view());
    let spots = scene.paint(&input(0, &ships)).1;
    let (a, b) = (spots[0].spot, spots[1].spot);
    assert_eq!(beam_at(&mut scene, &ships, 1_000, Some(0)), Some(a));
    assert_eq!(beam_at(&mut scene, &ships, 2_000, Some(0)), Some(a));
    assert_eq!(beam_at(&mut scene, &ships, 2_000, Some(1)), Some(a));
    let mid = beam_at(&mut scene, &ships, 2_500, Some(1)).unwrap_or_default();
    assert!(
        (mid.0 - i32::midpoint(a.0, b.0)).abs() <= 3,
        "{mid:?} between {a:?} and {b:?}"
    );
    assert_eq!(beam_at(&mut scene, &ships, 3_000, Some(1)), Some(b));
    assert_eq!(beam_at(&mut scene, &ships, 4_000, None), None);
}

#[test]
fn a_first_target_is_lit_on_its_spot_at_once() {
    let mut scene = Scene::new(1);
    let ships = two_ships(scene.view());
    let b = scene.paint(&input(0, &ships)).1[1].spot;
    assert_eq!(beam_at(&mut scene, &ships, 7_000, Some(1)), Some(b));
}

#[test]
fn a_change_mid_glide_starts_from_where_the_beam_is() {
    let mut scene = Scene::new(1);
    let mut ships = two_ships(scene.view());
    ships.push(ship_at(scene.view(), (130, 150), Rig::Ship, 3));
    let b = scene.paint(&input(0, &ships)).1[1].spot;
    beam_at(&mut scene, &ships, 0, Some(0));
    beam_at(&mut scene, &ships, 0, Some(1));
    let before = beam_at(&mut scene, &ships, 500, Some(1));
    assert_ne!(before, Some(b), "still on its way");
    assert_eq!(beam_at(&mut scene, &ships, 500, Some(2)), before);
}

#[test]
fn a_sailing_target_is_followed_on_every_frame_after_the_glide() {
    let mut scene = Scene::new(1);
    let mut ships = two_ships(scene.view());
    beam_at(&mut scene, &ships, 0, Some(0));
    beam_at(&mut scene, &ships, 1_000, Some(1));
    for (n, t_ms) in [3_000u64, 3_200, 3_400].into_iter().enumerate() {
        ships[1].x += fx(5);
        let mut i = input(t_ms, &ships);
        i.spotlight = Some(1);
        let spot = scene.paint(&i).1[1].spot;
        assert_eq!(scene.beam_end(), Some(spot), "frame {n}");
    }
}

#[test]
fn a_held_beam_adds_no_changed_cells_while_idle() {
    let mut scene = Scene::new(1);
    let ships = two_ships(scene.view());
    let mut frame = |t_ms: u64| {
        let mut i = input(t_ms, &ships);
        i.spotlight = Some(1);
        scene.paint(&i);
        scene.beam_end()
    };
    frame(0);
    let held = frame(10_000);
    assert_eq!(frame(10_200), held);
    assert_eq!(frame(10_400), held);
}

#[test]
fn a_frame_with_no_ice_is_the_frame_from_before_the_ice() {
    let sums: Vec<u64> = [1, 2]
        .into_iter()
        .map(|k| {
            let mut scene = Scene::new(k);
            let ships = two_ships(scene.view());
            scene.paint(&input(4_200, &ships)).0.checksum()
        })
        .collect();
    assert_eq!(sums, [4_008_777_369_712_886_583, 2_352_140_745_385_957_150]);
}

#[test]
fn a_sea_painted_ahead_changes_no_frame_and_spares_the_frame_that_turns_the_step() {
    let (mut plain, mut ahead) = (Scene::new(1), Scene::new(1));
    ahead.paint_sea_ahead(300);
    let mut repainted = Vec::new();
    for t_ms in (0..60).map(|n| n * 200) {
        // The ice grows on a frame that paints ahead and starts a thaw that steps on another.
        let mut at = input(t_ms, &[]);
        at.ice = if (3_800..7_000).contains(&t_ms) {
            600
        } else {
            0
        };
        let seen = Rc::new(RefCell::new(Vec::new()));
        let into = Rc::clone(&seen);
        let mut marks = Marks::new(move |m| into.borrow_mut().push(m));
        let got = ahead.paint_marked(&at, &mut marks).0.checksum();
        assert_eq!(got, plain.paint(&at).0.checksum(), "{t_ms}");
        if seen.borrow().contains(&Mark::Ran(Part::Sea)) {
            repainted.push(t_ms);
        }
    }
    // 4 s and 8 s repaint too, because the ice that changed just before took the early paint.
    assert_eq!(repainted, [0, 3_800, 4_000, 7_800, 8_000, 11_800]);
}

#[test]
fn a_sea_painted_ahead_takes_the_last_time_of_the_clock() {
    let (mut plain, mut ahead) = (Scene::new(1), Scene::new(1));
    ahead.paint_sea_ahead(300);
    // Twice, so that the second paint turns no step and looks ahead of one it already holds.
    for _ in 0..2 {
        let want = quiet(&mut plain, u64::MAX).checksum();
        assert_eq!(quiet(&mut ahead, u64::MAX).checksum(), want);
    }
}

#[test]
fn the_snow_has_no_step_of_its_own_so_a_tick_always_moves_it() {
    let view = View::new(1);
    let (a, b) = (snow_at(&view, 0), snow_at(&view, 200));
    assert_ne!(a, b, "the snow holds still for a tick");
    assert!(a.iter().any(|t| *t), "no pixel is touched by the snow");
    assert_eq!(snow_at(&view, 200), b, "the same moment, the same snow");
}
