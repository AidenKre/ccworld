//! What a sea step tells a reader of the frame: every block whose pixels it changed, and not
//! the blocks that the new sea leaves as they were.

use ccworld_term::Rgb;

use super::super::super::canvas::{Canvas, Seen};
use super::super::super::geo::View;
use super::super::super::ship::Rig;
use super::super::{SEA_STEP_S, Scene, SceneInput};
use super::ship_at;

/// Copies into `held` the blocks of `frame` that `frame` reports changed to a reader that was
/// told `seen`, and returns how many there were out of how many blocks the frame has.
fn follow(held: &mut Canvas, frame: &Canvas, seen: Option<Seen>) -> (usize, usize) {
    let (w, h) = (frame.width(), frame.height());
    let changes = frame.changes(seen).unwrap();
    let (across, down) = (
        usize::try_from((w + 7) / 8).unwrap(),
        usize::try_from((h + 3) / 4).unwrap(),
    );
    let mut marked = 0;
    for row in 0..down {
        for block in changes.blocks(row, across) {
            marked += 1;
            let (x0, y0) = (
                i32::try_from(block * 8).unwrap(),
                i32::try_from(row * 4).unwrap(),
            );
            for y in y0..(y0 + 4).min(h) {
                for x in x0..(x0 + 8).min(w) {
                    held.set(x, y, frame.get(x, y).unwrap());
                }
            }
        }
    }
    (marked, across * down)
}

#[test]
fn a_reader_following_the_changes_holds_the_frame_through_many_steps_and_less_than_all_blocks_change()
 {
    let view = View::sized(301, 101);
    let mut scene = Scene::for_view(view);
    scene.paint_sea_ahead(300);
    let at = |t_ms: u64, ice: u16, n: i32| {
        let ships = [
            ship_at(&view, (60 + n % 200, view.h - 60), Rig::Ship, 1),
            ship_at(&view, (view.w - 80 - n % 150, view.h - 90), Rig::Brig, 2),
        ];
        (t_ms, ice, ships)
    };
    let (t_ms, ice, ships) = at(0, 0, 0);
    let first = SceneInput {
        t_ms,
        ships: &ships,
        spotlight: Some(0),
        alarm: false,
        ice,
    };
    scene.paint(&first);
    let mut held = scene.frame().clone();
    let mut seen = scene.frame_mut().take_changes();
    let (mut steps, mut stepped_blocks, mut all_blocks) = (0, 0, 0);
    let mut last_step = 0;
    for n in 1..260i32 {
        let t_ms = u64::try_from(n).unwrap() * 500;
        // Ice comes at 20 s, thaws from 60 s, and the alarm and the spotlight come and go.
        let ice = match t_ms {
            0..20_000 => 0,
            20_000..60_000 => 900,
            _ => 100,
        };
        let (t_ms, ice, ships) = at(t_ms, ice, n);
        let input = SceneInput {
            t_ms,
            ships: &ships,
            spotlight: (n % 5 != 0).then_some(usize::try_from(n % 2).unwrap()),
            alarm: n % 7 < 3,
            ice,
        };
        let builds = scene.ice_builds();
        scene.paint(&input);
        // What the labels do: draw over the picture before it is read.
        let top = n % 380;
        scene
            .frame_mut()
            .rect((0, top), (view.w - 1, top + 5), Rgb::new(9, 9, 9), 128);
        let (marked, total) = follow(&mut held, scene.frame(), seen);
        assert!(held == *scene.frame(), "frame {n} at {t_ms} ms");
        let step = t_ms / 1000 / SEA_STEP_S;
        if step != last_step && scene.ice_builds() == builds {
            steps += 1;
            stepped_blocks += marked;
            all_blocks += total;
        }
        last_step = step;
        seen = scene.frame_mut().take_changes();
    }
    assert!(steps >= 10, "{steps} steps that left the ice as it was");
    // The sea of a step differs from the last in about three blocks of five (measured 56%).
    assert!(
        stepped_blocks * 10 < all_blocks * 7,
        "{stepped_blocks} of {all_blocks} blocks marked on steps"
    );
    assert!(
        stepped_blocks * 10 > all_blocks * 3,
        "{stepped_blocks} blocks marked on steps"
    );
}
