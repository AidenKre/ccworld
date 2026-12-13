//! Tests of which snow the scene draws.

use ccworld_term::Rgb;

use super::{Scene, SceneInput};
use crate::world::canvas::{Canvas, Under};
use crate::world::geo::View;
use crate::world::mark::Marks;
use crate::world::snowfall::{Snow, Snowfall};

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
fn a_scene_told_nothing_has_normal_snow_and_off_has_none() {
    let mut told_nothing = Scene::for_view(view());
    for t_ms in [0, 800, 5_000] {
        let normal = with(t_ms, |c| {
            Snowfall::new(&view(), Snow::Normal).paint(c, t_ms);
        });
        let off = with(t_ms, |_| {});
        assert_eq!(painted(&mut told_nothing, t_ms), normal, "t {t_ms}");
        assert_eq!(painted(&mut under(Snow::Normal), t_ms), normal, "t {t_ms}");
        assert_eq!(painted(&mut under(Snow::Off), t_ms), off, "t {t_ms}");
        assert_ne!(normal, off, "t {t_ms}");
    }
}

#[test]
fn each_level_paints_the_flakes_of_the_model_over_the_harbour() {
    for level in [Snow::Light, Snow::Normal, Snow::Heavy, Snow::ExtraHeavy] {
        let mut scene = under(level);
        for t_ms in [2_000, 2_100, 9_000] {
            let want = with(t_ms, |c| Snowfall::new(&view(), level).paint(c, t_ms));
            assert_eq!(painted(&mut scene, t_ms), want, "{level:?} t {t_ms}");
        }
    }
}

#[test]
fn another_snow_takes_over_at_the_next_paint() {
    let mut scene = under(Snow::Normal);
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
    let mut split = under(Snow::Normal);
    split.paint_marked_at(&empty(4_000), 4_300, &mut Marks::default());
    let split = split.frame_mut().pixels().to_vec();
    let want = with(4_000, |c| {
        Snowfall::new(&view(), Snow::Normal).paint(c, 4_300);
    });
    assert_eq!(split, want);
    let together = with(4_000, |c| {
        Snowfall::new(&view(), Snow::Normal).paint(c, 4_000);
    });
    assert_ne!(
        split, together,
        "the flakes of 4.3 s are not those of 4.0 s"
    );
    let mut same = under(Snow::Normal);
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
fn a_drifting_scene_paints_its_flakes_again_and_says_which_pixels_moved() {
    let mut scene = under(Snow::Normal);
    painted(&mut scene, 2_000);
    let mut canvas = scene.frame_mut().clone();
    let before = canvas.pixels().to_vec();
    let mut log = scene.flake_log().to_vec();
    let mut moved = Vec::new();
    assert!(scene.drift_onto(&mut canvas, 2_300, &mut log, &mut |x, y| moved.push((x, y))));
    let expected = with(2_000, |c| {
        Snowfall::new(&view(), Snow::Normal).paint(c, 2_300);
    });
    assert_eq!(canvas.pixels(), expected.as_slice());
    assert_ne!(moved, []);
    let w = usize::try_from(canvas.width()).unwrap();
    for (i, (was, now)) in before.iter().zip(canvas.pixels()).enumerate() {
        let (x, y) = (i32::try_from(i % w).unwrap(), i32::try_from(i / w).unwrap());
        assert!(
            was == now || moved.contains(&(x, y)),
            "{x},{y} changed unsaid"
        );
    }
    for &(x, y, was) in log.iter().rev() {
        canvas.set(x, y, was);
    }
    assert_eq!(canvas.pixels(), with(2_000, |_| {}).as_slice());
}

#[test]
fn a_scene_that_has_not_painted_whole_or_does_not_drift_paints_nothing_again() {
    let mut canvas = Canvas::new(view().w, view().h);
    let mut log = Vec::new();
    let mut said = 0;
    let mut scene = under(Snow::Normal);
    assert!(!scene.drift_onto(&mut canvas, 2_300, &mut log, &mut |_, _| said += 1));
    let mut scene = under(Snow::Off);
    painted(&mut scene, 2_000);
    assert!(!scene.drift_onto(&mut canvas, 2_300, &mut log, &mut |_, _| said += 1));
    assert_eq!((said, log.len()), (0, 0));
    assert_eq!(canvas, Canvas::new(view().w, view().h));
}

#[test]
fn drifting_the_frame_with_cells_kept_gives_the_copy_outside_them_and_the_kept_pixels_in_them() {
    let (mut copy, mut kept_scene) = (under(Snow::Normal), under(Snow::Normal));
    painted(&mut copy, 2_000);
    painted(&mut kept_scene, 2_000);
    let mut whole = copy.frame_mut().clone();
    let (across, down) = (usize::try_from(whole.width() / 2).unwrap(), 12);
    let mut under = Under::default();
    under.begin(across, down);
    for (cols, rows) in [(3..60, 1..3), (20..40, 4..9)] {
        for row in rows {
            for col in cols.clone() {
                under.keep(kept_scene.frame(), col, row);
            }
        }
    }
    under.seal();
    for (from, to) in [((6, 4), (119, 11)), ((40, 16), (79, 35))] {
        kept_scene
            .frame_mut()
            .rect(from, to, Rgb::new(255, 0, 0), 200);
    }
    let (mut a, mut b) = (copy.flake_log().to_vec(), kept_scene.flake_log().to_vec());
    let (mut said_a, mut said_b) = (Vec::new(), Vec::new());
    assert!(copy.drift_onto(&mut whole, 2_300, &mut a, &mut |x, y| said_a.push((x, y))));
    assert!(kept_scene.drift_frame(&mut under, 2_300, &mut b, &mut |x, y| said_b.push((x, y))));
    assert_eq!((said_a, a), (said_b, b));
    let mut kept = 0;
    for row in 0..down {
        for col in 0..across {
            let mut cell = Canvas::new(whole.width(), whole.height());
            let drifted = under.restore(&mut cell, col, row);
            let mut want = Canvas::new(whole.width(), whole.height());
            want.copy_cell(&whole, col, row);
            if !drifted {
                cell.copy_cell(kept_scene.frame(), col, row);
            }
            kept += usize::from(drifted);
            assert!(cell == want, "cell {col},{row}, kept {drifted}");
        }
    }
    assert_eq!(kept, 57 * 2 + 20 * 5);
}
