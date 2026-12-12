//! Tests of which snow the scene draws.

use ccworld_term::Rgb;

use super::{Scene, SceneInput};
use crate::world::canvas::Canvas;
use crate::world::fixed::secs;
use crate::world::geo::View;
use crate::world::mark::Marks;
use crate::world::snowfall::{Snow, Snowfall};
use crate::world::weather::paint_snowfall;

/// The view of a 136 x 40 window.
fn view() -> View {
    View::sized(136, 40)
}

/// The picture of an empty harbour at `t_ms`, with whatever snow `scene` was told.
fn painted(scene: &mut Scene, t_ms: u64) -> Vec<Rgb> {
    let input = SceneInput {
        t_ms,
        ships: &[],
        spotlight: None,
        alarm: false,
        ice: 0,
    };
    scene.paint(&input).0.pixels().to_vec()
}

/// A scene of [`view`] with `snow`.
fn under(snow: Snow) -> Scene {
    let mut scene = Scene::for_view(view());
    scene.set_snow(snow);
    scene
}

/// The picture with no snow at `t_ms`, with `snow` painted over it by `over`.
fn with(t_ms: u64, over: impl FnOnce(&mut Canvas)) -> Vec<Rgb> {
    let mut scene = under(Snow::Off);
    painted(&mut scene, t_ms);
    let canvas = scene.frame_mut();
    over(canvas);
    canvas.pixels().to_vec()
}

#[test]
fn a_scene_told_nothing_has_todays_snow_and_off_has_none() {
    let mut told_nothing = Scene::for_view(view());
    for t_ms in [0, 800, 5_000] {
        let today = with(t_ms, |c| paint_snowfall(c, &view(), secs(t_ms)));
        let off = with(t_ms, |_| {});
        assert_eq!(painted(&mut told_nothing, t_ms), today, "t {t_ms}");
        assert_eq!(painted(&mut under(Snow::Today), t_ms), today, "t {t_ms}");
        assert_eq!(painted(&mut under(Snow::Off), t_ms), off, "t {t_ms}");
        assert_ne!(today, off, "t {t_ms}");
    }
}

#[test]
fn each_level_paints_the_flakes_of_the_model_over_the_harbour() {
    for level in [Snow::Light, Snow::Medium, Snow::Heavy, Snow::ExtraHeavy] {
        let mut scene = under(level);
        for t_ms in [2_000, 2_100, 9_000] {
            let want = with(t_ms, |c| Snowfall::new(&view(), level).paint(c, t_ms));
            assert_eq!(painted(&mut scene, t_ms), want, "{level:?} t {t_ms}");
        }
    }
}

#[test]
fn another_snow_takes_over_at_the_next_paint() {
    let mut scene = under(Snow::Medium);
    let medium = painted(&mut scene, 3_000);
    scene.set_snow(Snow::Heavy);
    let heavy = painted(&mut scene, 3_000);
    assert_ne!(heavy, medium);
    assert_eq!(heavy, painted(&mut under(Snow::Heavy), 3_000));
}

/// The input of an empty harbour at `t_ms`.
fn empty(t_ms: u64) -> SceneInput<'static> {
    SceneInput {
        t_ms,
        ships: &[],
        spotlight: None,
        alarm: false,
        ice: 0,
    }
}

#[test]
fn the_snow_can_be_at_a_moment_of_its_own_while_all_else_stays_at_the_frames() {
    let mut split = under(Snow::Medium);
    split.paint_marked_at(&empty(4_000), 4_300, &mut Marks::default());
    let split = split.frame_mut().pixels().to_vec();
    let want = with(4_000, |c| {
        Snowfall::new(&view(), Snow::Medium).paint(c, 4_300);
    });
    assert_eq!(split, want);
    let together = with(4_000, |c| {
        Snowfall::new(&view(), Snow::Medium).paint(c, 4_000);
    });
    assert_ne!(
        split, together,
        "the flakes of 4.3 s are not those of 4.0 s"
    );
    let mut same = under(Snow::Medium);
    assert_eq!(
        painted(&mut same, 4_000),
        together,
        "a paint at one moment is the split paint with both the same"
    );
}

#[test]
fn a_paint_tells_the_pixels_its_flakes_changed_and_what_they_held() {
    let mut scene = under(Snow::Heavy);
    painted(&mut scene, 2_000);
    let mut frame = scene.frame_mut().clone();
    let log = scene.flake_log().to_vec();
    assert_ne!(log, []);
    for &(x, y, was) in log.iter().rev() {
        frame.set(x, y, was);
    }
    assert_eq!(frame.pixels(), with(2_000, |_| {}).as_slice());
    let mut off = under(Snow::Off);
    painted(&mut off, 2_000);
    assert_eq!(off.flake_log(), []);
    painted(&mut scene, 2_100);
    assert_ne!(scene.flake_log(), log, "one log for each paint");
}

#[test]
fn a_drifting_scene_paints_its_flakes_onto_another_canvas_and_says_so() {
    let mut scene = under(Snow::Medium);
    painted(&mut scene, 2_000);
    let mut elsewhere = Canvas::new(view().w, view().h);
    let mut log = Vec::new();
    assert!(scene.drift_onto(&mut elsewhere, 2_300, &mut log));
    let mut plain = Canvas::new(view().w, view().h);
    Snowfall::new(&view(), Snow::Medium).paint(&mut plain, 2_300);
    assert_eq!(elsewhere, plain);
    for &(x, y, was) in log.iter().rev() {
        elsewhere.set(x, y, was);
    }
    assert_eq!(elsewhere, Canvas::new(view().w, view().h));
    for snow in [Snow::Today, Snow::Off] {
        let mut scene = under(snow);
        let mut log = Vec::new();
        assert!(
            !scene.drift_onto(&mut elsewhere, 2_300, &mut log),
            "{snow:?}"
        );
    }
}
