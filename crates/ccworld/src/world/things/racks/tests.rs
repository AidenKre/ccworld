//! Tests for the fish rack: the lengths that come of the amounts, the bars it paints at both
//! scales, its picture, and that a scene which changes its bars shows what a new one would.

use super::*;
use crate::world::scene::{Scene, SceneInput};
use crate::world::snowfall::Snow;

/// Amounts that are all different.
const MIXED: Catch = [3, 8, 0, 1, 7, 2, 6, 4];

fn views() -> [View; 4] {
    [
        View::new(1),
        View::new(2),
        View::sized(136, 40),
        View::sized(272, 80),
    ]
}

fn coarse() -> Place {
    Place::of(&View::sized(136, 40))
}

#[test]
fn a_bar_is_its_share_of_the_largest_amount_in_whole_pixels() {
    // The rack is eight pixels deep.
    let got = heights(coarse(), &[0, 1, 1000, 500, 374, 376, 56, 190]);
    assert_eq!(got, [0, 1, 8, 4, 3, 3, 1, 2]);
    // One hour with anything, however little, fills its bar and no other.
    let got = heights(coarse(), &[0, 0, 0, 1, 0, 0, 0, 0]);
    assert_eq!(got, [0, 0, 0, 8, 0, 0, 0, 0]);
    assert_eq!(heights(coarse(), &[0; BARS]), [0; BARS]);
    assert_eq!(heights(coarse(), &[u64::MAX; BARS]), [8; BARS]);
    // The fine view's rack is twice as deep.
    let fine = Place::of(&View::new(2));
    assert_eq!(heights(fine, &[1, 2, 4, 0, 0, 0, 0, 0])[..3], [4, 8, 16]);
}

/// The rows from the top of bar `i` down in its column `x` that differ from the empty rack.
fn hanging(c: &Canvas, empty: &Canvas, place: Place, (i, x): (i32, i32)) -> i32 {
    let fish = |below: &i32| {
        let at = (
            place.x0 + 1 + i * 3 * place.k + x,
            place.yy - place.depth() + 1 + below,
        );
        c.get(at.0, at.1) != empty.get(at.0, at.1)
    };
    i32::try_from((0..place.depth()).take_while(fish).count()).unwrap()
}

#[test]
fn each_bar_hangs_as_long_as_its_height_and_two_pixels_wide_at_each_scale() {
    for view in views() {
        let place = Place::of(&view);
        let want = heights(place, &MIXED);
        let painted = |heights: &Heights| {
            let mut c = Canvas::new(view.w, view.h);
            paint(&mut c, place, heights);
            c
        };
        let (c, empty) = (painted(&want), painted(&[0; BARS]));
        for (i, &len) in (0..).zip(&want) {
            for x in 0..2 * view.k {
                assert_eq!(
                    hanging(&c, &empty, place, (i, x)),
                    len,
                    "bar {i} of {view:?}"
                );
            }
        }
    }
}

#[test]
fn the_picture_holds_what_the_cells_would_be_painted_with() {
    for view in views() {
        let place = Place::of(&view);
        let heights = heights(place, &MIXED);
        let piece = picture(place, &heights).unwrap();
        let ground = Rgb::new(120, 130, 150);
        let mut want = Canvas::new(view.w, view.h);
        want.rect((0, 0), (view.w - 1, view.h - 1), ground, 256);
        let mut got = want.clone();
        paint(&mut want, place, &heights);
        let wide = usize::from(piece.picture.width);
        for (n, p) in piece.picture.rgba.as_chunks::<4>().0.iter().enumerate() {
            let x = piece.at.0 + i32::try_from(n % wide).unwrap();
            let y = piece.at.1 + i32::try_from(n / wide).unwrap();
            let alpha = (u32::from(p[3]) * 256 + 127) / 255;
            got.blend(
                x,
                y,
                Rgb::new(p[0], p[1], p[2]),
                u16::try_from(alpha).unwrap(),
            );
        }
        for y in 0..view.h {
            for x in 0..view.w {
                let (a, b) = (got.get(x, y).unwrap(), want.get(x, y).unwrap());
                let near = |a: u8, b: u8| a.abs_diff(b) <= 3;
                assert!(
                    near(a.r, b.r) && near(a.g, b.g) && near(a.b, b.b),
                    "{x},{y} {view:?}"
                );
            }
        }
    }
}

fn input(t_ms: u64) -> SceneInput<'static> {
    SceneInput {
        t_ms,
        ships: &[],
        spotlight: None,
        alarm: false,
        ice: 300,
    }
}

/// The pixels in which `a` and `b` differ.
fn differing(a: &Canvas, b: &Canvas) -> Vec<(i32, i32)> {
    (0..a.height())
        .flat_map(|y| (0..a.width()).map(move |x| (x, y)))
        .filter(|&(x, y)| a.get(x, y) != b.get(x, y))
        .collect()
}

#[test]
fn a_changed_bar_looks_as_if_painted_fresh_and_nothing_else_changes() {
    let mut one_more = MIXED;
    one_more[2] = 5;
    // 608x160 cells is past the size from which the frame tracks its writes.
    let large = View::sized(608, 160);
    for view in views().into_iter().chain([large]) {
        let place = Place::of(&view);
        let mut scene = Scene::for_view(view);
        scene.set_snow(Snow::default());
        let empty = scene.paint(&input(0)).0.clone();
        let mut at = 0;
        for catch in [MIXED, one_more, [1; BARS], [0; BARS]] {
            at += 200;
            scene.set_catch(&catch);
            let got = scene.paint(&input(at)).0.clone();
            let mut fresh = Scene::for_view(view);
            fresh.set_snow(Snow::default());
            fresh.set_catch(&catch);
            let want = fresh.paint(&input(at)).0;
            assert_eq!(differing(&got, want), [], "{view:?} {catch:?}");
        }
        scene.set_catch(&MIXED);
        let got = scene.paint(&input(0)).0;
        let moved = differing(got, &empty);
        assert_ne!(moved, []);
        let in_rack = |&(x, y): &(i32, i32)| {
            (place.x0..place.x0 + place.span()).contains(&x)
                && (place.yy - place.depth() + 1..=place.yy + 1).contains(&y)
        };
        assert!(moved.iter().all(in_rack), "{moved:?}");
    }
}

#[test]
fn the_base_is_built_again_only_when_what_it_holds_changes() {
    let mut rack = Rack::new(&View::sized(136, 40));
    rack.show(&[100, 0, 0, 0, 0, 0, 0, 1000]);
    assert!(rack.take_changed());
    // The same pixels from other amounts.
    rack.show(&[101, 0, 0, 0, 0, 0, 0, 1000]);
    assert!(!rack.take_changed());
    // Becoming a picture takes it out of the cells; a new height then changes only that.
    rack.set_pictures(true);
    assert!(rack.take_changed());
    let before = rack.piece().unwrap().picture.clone();
    rack.set_pictures(true);
    rack.show(&[900, 0, 0, 0, 0, 0, 0, 1000]);
    assert!(!rack.take_changed());
    assert_ne!(rack.piece().unwrap().picture, before);
    rack.set_pictures(false);
    assert!(rack.take_changed());
    assert_eq!(rack.piece(), None);
}

#[test]
fn a_scene_made_again_keeps_the_bars_and_the_picture() {
    for pictures in [false, true] {
        let mut scene = Scene::for_view(View::sized(136, 40));
        scene.set_catch(&MIXED);
        scene.set_pictures(pictures);
        let got = scene.paint(&input(0)).0.clone();
        let mut cold = scene.cold();
        assert_eq!(cold.paint(&input(0)).0, &got);
        assert_eq!(cold.rack(), scene.rack());
    }
}
