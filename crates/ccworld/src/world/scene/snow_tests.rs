//! Tests of which snow the scene draws.

use ccworld_term::Rgb;

use super::{Scene, SceneInput};
use crate::world::canvas::Canvas;
use crate::world::fixed::secs;
use crate::world::geo::View;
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
