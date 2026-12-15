//! A large scene holds its base as runs. Frame after frame it must give the pixels, and an
//! encoder that follows its changes the cells, of a scene that holds the base as pixels.

use ccworld_term::{Cell, Frame, Rgb, Style};

use super::super::super::canvas::{Canvas, Under};
use super::super::super::geo::View;
use super::super::super::ship::Rig;
use super::super::base::Base;
use super::super::{Scene, SceneInput};
use super::ship_at;
use crate::render::octant::Encoder;

const BLANK: Cell = Cell::Glyph {
    ch: ' ',
    style: Style {
        fg: Rgb::new(0, 0, 0),
        bg: Rgb::new(0, 0, 0),
        bold: false,
    },
};

/// Time, ice, whether the alarm is on and which ship is lit: steady frames, a sea painted
/// ahead and a step that turns, ice that comes, grows and thaws, and ice that changes on a
/// frame painted ahead.
const FRAMES: [(u64, u16, bool, Option<usize>); 16] = [
    (0, 0, false, None),
    (200, 0, false, Some(0)),
    (400, 0, false, Some(1)),
    (3_800, 0, true, Some(1)),
    (4_000, 0, true, Some(1)),
    (4_200, 600, false, Some(0)),
    (4_400, 600, false, None),
    (7_800, 1_000, false, None),
    (8_000, 1_000, false, Some(0)),
    (8_200, 200, false, Some(0)),
    (8_600, 200, false, None),
    (9_400, 200, true, Some(1)),
    (11_900, 200, false, Some(1)),
    (12_000, 0, false, None),
    (30_000, 0, false, Some(0)),
    (30_200, 0, false, None),
];

#[test]
fn a_new_scene_holds_runs_when_large_and_pixels_when_small() {
    let small = Scene::for_view(View::sized(136, 40));
    assert!(matches!(small.base, Base::Pixels(_)));
    assert!(small.frame() == &small.sea_layer(), "small");
    let large = Scene::for_view(View::sized(301, 101));
    assert!(matches!(large.base, Base::Runs(_)));
    assert!(large.frame() == &large.sea_layer(), "large");
}

#[test]
fn the_runs_take_under_a_third_of_the_pixels() {
    let view = View::sized(408, 120);
    let mut scene = Scene::for_view(view);
    for ice in [0, 1_000] {
        scene.paint(&SceneInput {
            t_ms: 0,
            ships: &[],
            spotlight: None,
            alarm: false,
            ice,
        });
        let Base::Runs(runs) = &scene.base else {
            panic!("a scene of 408 x 120 cells holds runs");
        };
        // A byte a pixel, against three.
        let pixels = usize::try_from(view.w * view.h).unwrap();
        assert!(runs.bytes() < pixels, "{} bytes", runs.bytes());
    }
}

#[test]
fn frames_and_cells_are_those_of_a_base_held_as_pixels() {
    // Both track; the first is not a whole number of blocks wide.
    for (cols, rows) in [(301u16, 101u16), (408, 120)] {
        let view = View::sized(cols, rows);
        let mut runs = Scene::for_view(view);
        let mut pixels = Scene::for_view(view);
        pixels.base = Base::Pixels(Canvas::new(view.w, view.h));
        runs.paint_sea_ahead(300);
        pixels.paint_sea_ahead(300);
        let mut follower = Encoder::default();
        let mut got = Frame::new(cols, rows, BLANK);
        let mut want = Frame::new(cols, rows, BLANK);
        let mut whole = Encoder::default();
        for (n, (t_ms, ice, alarm, spotlight)) in (0..).zip(FRAMES) {
            let tag = format!("{cols}x{rows} frame {n} t {t_ms}");
            let ships = [
                ship_at(&view, (60 + 9 * n, view.h - 60), Rig::Ship, 1),
                ship_at(&view, (view.w - 80 - 7 * n, view.h - 90), Rig::Brig, 2),
            ];
            let input = SceneInput {
                t_ms,
                ships: &ships,
                spotlight,
                alarm,
                ice,
            };
            let drawn = runs.paint(&input).1.len();
            assert_eq!(pixels.paint(&input).1.len(), drawn, "{tag}");
            assert!(runs.frame() == pixels.frame(), "{tag}");
            // What the labels and bars do: draw over the picture before it is encoded.
            for scene in [&mut runs, &mut pixels] {
                let at = n * 13;
                scene
                    .frame_mut()
                    .rect((0, at), (view.w - 1, at + 5), Rgb::new(9, 9, 9), 128);
            }
            follower.encode_tracked(runs.frame_mut(), &mut got, 0, 0);
            whole.encode(pixels.frame(), &mut want, 0, 0);
            assert!(got == want, "cells {tag}");
            // A snow frame between two paints writes on the picture too.
            let mut moved = Vec::new();
            assert!(
                runs.drift_frame(&mut Under::default(), t_ms + 100, &mut |x, y| {
                    moved.push((x, y));
                })
            );
            assert!(pixels.drift_frame(&mut Under::default(), t_ms + 100, &mut |_, _| ()));
            assert!(runs.frame() == pixels.frame(), "snow {tag}");
            for (x, y) in moved {
                runs.frame_mut().mark_changed(x, y);
            }
            follower.encode_tracked(runs.frame_mut(), &mut got, 0, 0);
            whole.encode(pixels.frame(), &mut want, 0, 0);
            assert!(got == want, "snow cells {tag}");
        }
    }
}
