//! Tests that the frames of a scene whose canvas notes its writes equal, pixel for pixel and
//! cell for cell, those of a scene whose canvas does not, while the sea is repainted ahead,
//! turned and covered with ice.

use ccworld_term::{Cell, Frame, Rgb, Style};

use super::super::Encoder;
use crate::world::geo::View;
use crate::world::scene::{Scene, SceneInput};

const BLANK: Cell = Cell::Glyph {
    ch: '.',
    style: Style {
        fg: Rgb::new(1, 2, 3),
        bg: Rgb::new(3, 2, 1),
        bold: false,
    },
};

/// Every cell of `f`, to compare two frames.
fn cells(f: &Frame) -> Vec<Option<Cell>> {
    (0..f.rows())
        .flat_map(|r| (0..f.cols()).map(move |c| f.get(c, r)))
        .collect()
}

/// Frames at `(t_ms, ice)`: paint-ahead frames (3,700 and 7,800 with the lead of 300 ms), the
/// frames that turn the step, ice that comes and goes on both, and frames between.
const FRAMES: [(u64, u16); 14] = [
    (0, 0),
    (100, 0),
    (3_600, 0),
    (3_700, 300),
    (3_800, 300),
    (3_900, 300),
    (4_000, 600),
    (4_100, 600),
    (4_200, 1_000),
    (7_700, 1_000),
    (7_800, 600),
    (7_900, 600),
    (8_000, 0),
    (8_100, 0),
];

/// Paints `FRAMES` on two scenes of `view`, the first with a frame that notes its writes and
/// the second with one that does not, and asks that they agree on every frame, as pixels and
/// as the cells the encoder makes of them, the first encoded from its changes only.
fn agree(view: View, track_first: bool, track_second: bool) {
    let (mut a, mut b) = (Scene::for_view(view), Scene::for_view(view));
    for (scene, tracked) in [(&mut a, track_first), (&mut b, track_second)] {
        scene.paint_sea_ahead(300);
        // `clone` does not track, whatever the scene chose.
        *scene.frame_mut() = scene.frame().clone();
        if tracked {
            scene.frame_mut().track();
        }
    }
    let (cols, rows) = (
        u16::try_from(view.w / 2).unwrap(),
        u16::try_from(view.h / 4).unwrap(),
    );
    let (mut fast, mut full) = (Encoder::default(), Encoder::default());
    for (t_ms, ice) in FRAMES {
        let input = SceneInput {
            t_ms,
            ships: &[],
            spotlight: None,
            alarm: false,
            ice,
        };
        let (tracked, _) = a.paint(&input);
        let (plain, _) = b.paint(&input);
        assert!(
            tracked.pixels() == plain.pixels(),
            "{}x{} t {t_ms} ice {ice}: pixels",
            view.w,
            view.h
        );
        let (mut x, mut y) = (Frame::new(cols, rows, BLANK), Frame::new(cols, rows, BLANK));
        fast.encode_tracked(tracked, &mut x, 0, 0);
        full.encode(plain, &mut y, 0, 0);
        assert!(
            cells(&x) == cells(&y),
            "{}x{} t {t_ms} ice {ice}: cells",
            view.w,
            view.h
        );
    }
}

#[test]
fn a_tracked_tall_scene_paints_and_encodes_as_an_untracked_one_does() {
    // 30,000 cells, the first size that tracks of itself.
    agree(View::sized(300, 100), true, false);
}

#[test]
fn a_tracked_short_scene_paints_and_encodes_as_an_untracked_one_does() {
    // 20 rows: the glints reach below the last row of sea and add to the rows under it.
    agree(View::sized(1_500, 20), true, false);
}

#[test]
fn a_window_under_the_limit_paints_the_same_tracked_and_not() {
    agree(View::sized(40, 24), true, false);
    agree(View::sized(30, 12), true, false);
}
