//! Tests for the fish racks: the lengths that come of the amounts, the bars they paint in both
//! views, and that a scene which changes its bars shows the picture it would show had its
//! standing things been painted with those bars from the start.

use super::*;
use crate::world::scene::{Scene, SceneInput};
use crate::world::snowfall::Snow;
use crate::world::things::paint_things_hung;

/// Amounts that are all different, for every bar.
const MIXED: Catch = [3, 9, 0, 1, 7, 2, 8, 4, 5, 0, 9, 1, 6, 2, 8, 3];

fn views() -> [View; 4] {
    [
        View::new(1),
        View::new(2),
        View::sized(136, 40),
        View::sized(272, 80),
    ]
}

/// Eight amounts in the newest bars, the rest at nothing.
fn newest(eight: [u64; 8]) -> Catch {
    let mut catch = [0; BARS];
    catch[8..].copy_from_slice(&eight);
    catch
}

#[test]
fn a_bar_is_its_share_of_the_largest_amount_shown_in_whole_pixels() {
    let coarse = View::sized(136, 40);
    // The rack is four pixels deep.
    let got = heights(&coarse, &newest([0, 1, 1000, 500, 374, 376, 124, 126]));
    assert_eq!(got[8..], [0, 1, 4, 2, 1, 2, 1, 1]);
    assert_eq!(got[..8], [0; 8]);
    // One hour with anything, however little, fills its bar and no other.
    assert_eq!(
        heights(&coarse, &newest([0, 0, 0, 1, 0, 0, 0, 0]))[8..],
        [0, 0, 0, 4, 0, 0, 0, 0]
    );
    assert_eq!(heights(&coarse, &[0; BARS]), [0; BARS]);
    assert_eq!(heights(&coarse, &newest([u64::MAX; 8]))[8..], [4; 8]);
}

#[test]
fn only_the_amounts_a_view_shows_set_the_largest() {
    let mut catch = newest([10; 8]);
    catch[0] = 1000;
    // The coarse view does not show the older eight.
    assert_eq!(
        heights(&View::sized(136, 40), &catch)[..9],
        [0, 0, 0, 0, 0, 0, 0, 0, 4]
    );
    let fine = heights(&View::new(2), &catch);
    assert_eq!((fine[0], fine[8]), (7, 1));
}

/// The rows from the rail down in the column of bar `i` of `rack` that the bar changed: `c`
/// against the same picture with the racks `empty`.
fn hanging(c: &Canvas, empty: &Canvas, rack: &Rack, i: i32) -> i32 {
    let fish = |below| {
        let at = (rack.column(i), rack.top() + below);
        c.get(at.0, at.1) != empty.get(at.0, at.1)
    };
    i32::try_from((0..rack.depth).take_while(|&below| fish(below)).count()).unwrap()
}

/// The racks of `view` and the pixel lengths [`MIXED`] asks of them, each with the picture
/// painted with those lengths and the one painted with the racks empty.
fn painted_mixed(view: View) -> (Vec<Rack>, Heights, Canvas, Canvas) {
    let mask = LandMask::new(&view);
    let painted = |heights: &Heights| {
        let mut c = Canvas::new(view.w, view.h);
        paint_things_hung(&mut c, &view, &mask, heights);
        c
    };
    let want = heights(&view, &MIXED);
    (racks(&view), want, painted(&want), painted(&[0; BARS]))
}

#[test]
fn painted_bars_are_on_the_canvas_in_both_views() {
    for view in views() {
        let (all, want, c, empty) = painted_mixed(view);
        // The first rack, whose right half nothing stands in front of; the fine view's other
        // rack is off the land and is not painted.
        let rack = &all[0];
        for i in 4..8 {
            assert_eq!(
                hanging(&c, &empty, rack, i),
                want[rack.first + usize::try_from(i).unwrap()],
                "bar {i} of {view:?}"
            );
        }
    }
}

#[test]
fn the_cottage_in_front_covers_the_oldest_bar_of_the_coarse_view() {
    let (all, want, c, empty) = painted_mixed(View::sized(136, 40));
    assert!(want[all[0].first] > 0);
    assert_eq!(hanging(&c, &empty, &all[0], 0), 0);
}

fn input(t_ms: u64, ice: u16) -> SceneInput<'static> {
    SceneInput {
        t_ms,
        ships: &[],
        spotlight: None,
        alarm: false,
        ice,
    }
}

/// A scene of `view` whose standing things are painted with `catch` on the racks, with no bar
/// left to hang afterwards.
fn painted_with(view: View, catch: &Catch) -> Scene {
    let mut scene = Scene::for_view(view);
    scene.paint_statics_hung(&heights(&view, catch));
    scene
}

/// The pixels in which `a` and `b` differ.
fn differing(a: &Canvas, b: &Canvas) -> Vec<(i32, i32)> {
    (0..a.height())
        .flat_map(|y| (0..a.width()).map(move |x| (x, y)))
        .filter(|&(x, y)| a.get(x, y) != b.get(x, y))
        .collect()
}

/// Whether `(x, y)` lies where a bar of `view` can hang.
fn in_a_rack(view: &View, (x, y): (i32, i32)) -> bool {
    racks(view)
        .iter()
        .any(|r| (r.column(0)..=r.column(7)).contains(&x) && (r.top()..=r.yy).contains(&y))
}

#[test]
fn a_changed_bar_looks_as_if_painted_fresh_and_nothing_else_changes() {
    let mut one_more = MIXED;
    one_more[2] = 5;
    one_more[10] = 1;
    // 608x160 cells is past the size from which the frame tracks its writes.
    let large = View::sized(608, 160);
    for view in views().into_iter().chain([large]) {
        let mut scene = Scene::for_view(view);
        scene.set_snow(Snow::default());
        let empty = scene.paint(&input(0, 300)).0.clone();
        let mut at = 0;
        for catch in [MIXED, one_more, [1; BARS], [0; BARS]] {
            at += 200;
            scene.set_catch(&catch);
            let got = scene.paint(&input(at, 300)).0.clone();
            let mut fresh = painted_with(view, &catch);
            fresh.set_snow(Snow::default());
            let want = fresh.paint(&input(at, 300)).0;
            assert_eq!(differing(&got, want), [], "{view:?} {catch:?}");
        }
        scene.set_catch(&MIXED);
        let got = scene.paint(&input(0, 300)).0;
        let moved = differing(got, &empty);
        assert_ne!(moved, []);
        assert!(moved.iter().all(|&p| in_a_rack(&view, p)), "{moved:?}");
    }
}

#[test]
fn every_length_of_every_bar_looks_as_if_painted_fresh() {
    for view in views() {
        let mut scene = Scene::for_view(view);
        let deep = racks(&view)[0].depth;
        for bar in 0..BARS {
            for len in 0..=deep {
                // One bar at the largest amount sets the scale; the other is `len` of it.
                let mut catch = [0; BARS];
                catch[15] = u64::try_from(deep).unwrap();
                catch[bar] = u64::try_from(len).unwrap();
                scene.set_catch(&catch);
                let got = scene.paint(&input(0, 0)).0.clone();
                let mut fresh = painted_with(view, &catch);
                let want = fresh.paint(&input(0, 0)).0;
                assert_eq!(differing(&got, want), [], "{view:?} bar {bar} len {len}");
            }
        }
    }
}

#[test]
fn the_base_is_built_again_only_when_a_length_changes() {
    let mut scene = Scene::for_view(View::sized(136, 40));
    scene.set_catch(&newest([100, 0, 0, 0, 0, 0, 0, 1000]));
    scene.paint(&input(0, 0));
    assert!(!scene.racks_changed());
    // The same pixels from other amounts.
    scene.set_catch(&newest([101, 0, 0, 0, 0, 0, 0, 1000]));
    assert!(!scene.racks_changed());
    scene.set_catch(&newest([900, 0, 0, 0, 0, 0, 0, 1000]));
    assert!(scene.racks_changed());
}

#[test]
fn a_scene_made_again_keeps_the_bars() {
    let mut scene = Scene::for_view(View::sized(136, 40));
    scene.set_catch(&MIXED);
    let got = scene.paint(&input(0, 0)).0.clone();
    assert_eq!(scene.cold().paint(&input(0, 0)).0, &got);
}
