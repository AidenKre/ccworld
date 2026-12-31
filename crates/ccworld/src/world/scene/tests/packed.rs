//! The sea and the base are held packed: they must equal the pictures built the plain way,
//! pixel for pixel, at every size and step.

use super::super::super::backdrop::paint_sky_and_sea;
use super::super::super::canvas::Canvas;
use super::super::super::fair::{Stands, paint_stands};
use super::super::super::fixed::fx;
use super::super::super::geo::View;
use super::super::{Scene, SceneInput, sea_step};

/// The picture the sea and the base are built to be: the sky and sea of the step of `t_ms`
/// painted on black, then the ice and the statics of `scene` laid over it.
fn plain(scene: &Scene, t_ms: u64) -> (Canvas, Canvas) {
    let view = scene.view;
    let mut sea = Canvas::new(view.w, view.h);
    let step = i32::try_from(sea_step(t_ms)).unwrap_or(0);
    paint_sky_and_sea(&mut sea, &view, fx(step));
    let mut base = sea.clone();
    base.lay(&scene.ice, (0, 0));
    base.lay(&scene.statics, (0, 0));
    scene.rack.lay(&mut base);
    paint_stands(&mut base, scene.stands());
    (sea, base)
}

fn at(t_ms: u64, ice: u16) -> SceneInput<'static> {
    SceneInput {
        t_ms,
        ships: &[],
        spotlight: None,
        alarm: false,
        ice,
    }
}

#[test]
fn the_packed_sea_and_base_equal_the_plain_pictures_at_every_size_and_step() {
    let views = [
        View::new(1),
        View::sized(40, 24),
        View::sized(144, 48),
        View::sized(408, 120),
    ];
    for view in views {
        for lead in [0, 300] {
            let mut scene = Scene::for_view(view);
            scene.paint_sea_ahead(lead);
            // Ice that comes, stays and thaws, on frames that turn the step and on others.
            let frames = [
                (0, 0),
                (3_900, 0),
                (4_000, 600),
                (7_900, 600),
                (8_100, 1_000),
            ];
            scene.set_fair(&Stands {
                tents: vec![((4, 32), 0), ((view.w - 8, 28), 1)],
                lights: vec![(40, 50), (0, 60)],
            });
            for (t_ms, ice) in frames.into_iter().chain([(12_000, 200), (30_000, 0)]) {
                scene.paint(&at(t_ms, ice));
                let (_, base) = plain(&scene, t_ms);
                let tag = format!("{}x{} lead {lead} t {t_ms}", view.w, view.h);
                assert!(scene.base == base, "base {tag}");
                // The sea is that of the step shown or, painted ahead, of the next.
                let held = scene.sea_second.unwrap_or(0);
                let (sea, _) = plain(&scene, held * 1_000);
                assert!(scene.sea_layer() == sea, "sea {tag}");
            }
        }
    }
}

#[test]
fn a_window_too_short_for_the_glints_keeps_what_each_repaint_adds_below_the_sea() {
    // The glints reach below the last sea row on a window of under 21 rows, and each repaint
    // adds to them: the sea is the repaint of the sea before it.
    let mut scene = Scene::for_view(View::sized(30, 12));
    let view = scene.view;
    let mut model = Canvas::new(view.w, view.h);
    paint_sky_and_sea(&mut model, &view, 0);
    // The scene paints the sea again at the first frame, over the one it was built with.
    let mut held = None;
    for t_ms in [0, 1_000, 4_000, 5_000, 8_000, 40_000] {
        scene.paint(&at(t_ms, 0));
        if held != scene.sea_second {
            held = scene.sea_second;
            paint_sky_and_sea(
                &mut model,
                &view,
                fx(i32::try_from(sea_step(t_ms)).unwrap_or(0)),
            );
        }
        assert!(scene.sea_layer() == model, "t {t_ms}");
    }
}
