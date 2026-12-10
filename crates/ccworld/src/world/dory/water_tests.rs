//! The water map's tests, and the helpers other dory tests read the water with.

use std::cell::RefCell;
use std::rc::Rc;

use ccworld_term::Rgb;

use super::super::canvas::Canvas;
use super::super::geo::{LandMask, View};
use super::super::scene::paint_solid_statics;
use super::plan::drift_room;
use super::sprite::glow_reach;
use super::water::{Water, clear, clear_row};
use super::{dory_box, dory_size};

/// The water of `view`, read once per view on this thread: tests ask for it thousands of times.
pub(super) fn water(view: &View) -> Rc<Water> {
    thread_local! {
        static SEEN: RefCell<Vec<(View, Rc<Water>)>> = const { RefCell::new(Vec::new()) };
    }
    SEEN.with_borrow_mut(|seen| {
        if let Some((_, w)) = seen.iter().find(|(v, _)| v == view) {
            return Rc::clone(w);
        }
        let w = Rc::new(Water::for_view(view));
        seen.push((*view, Rc::clone(&w)));
        w
    })
}

/// Whether the static picture covers each pixel of `view`, row by row, worked out on its own
/// canvases over every row: what the water map is checked against.
pub(super) fn picture_cover(view: &View) -> Vec<bool> {
    let mask = LandMask::new(view);
    let ground = |col: Rgb| {
        let mut c = Canvas::new(view.w, view.h);
        for y in 0..view.h {
            c.hline(0, view.w - 1, y, col, 256);
        }
        let blank = c.pixels().to_vec();
        paint_solid_statics(&mut c, view, &mask);
        let changed: Vec<bool> = c.pixels().iter().zip(blank).map(|(p, b)| *p != b).collect();
        changed
    };
    let (a, b) = (ground(Rgb::new(0, 0, 0)), ground(Rgb::new(77, 133, 201)));
    a.iter().zip(b).map(|(a, b)| *a || b).collect()
}

/// The water of a `w` by `h` picture whose covered pixels are true in `cover`, row by row.
pub(super) fn from_cover(w: i32, h: i32, cover: &[bool]) -> Water {
    Water::from_rows(w, 0..h, |x, y| {
        usize::try_from(y * w + x).is_ok_and(|i| cover.get(i).copied().unwrap_or(false))
    })
}

#[test]
fn columns_off_the_picture_count_as_covered() {
    let view = View::new(1);
    let open = Water::from_rows(view.w, 0..view.h, |_, _| false);
    let y = i32::midpoint(view.hz, view.bottom);
    let room = (1, 1);
    let (x0, _, x1, _) = dory_box(&view, (0, y));
    let long = x1 - x0 + 1;
    // The lantern's glow reaches past the box as well, on whichever side the bow points.
    let side = room.0 + glow_reach(dory_size(&view));
    assert!(clear(&view, &open, (side, y), room));
    assert!(!clear(&view, &open, (side - 1, y), room));
    assert!(clear(&view, &open, (view.w - long - side, y), room));
    assert!(!clear(&view, &open, (view.w - long - side + 1, y), room));
}

#[test]
fn the_kept_rows_answer_every_box_a_dory_on_the_sea_asks_about() {
    for k in [1, 2] {
        let view = View::new(k);
        let cover = picture_cover(&view);
        let water = Water::for_view(&view);
        let glow = glow_reach(dory_size(&view));
        for room in [drift_room(&view), (drift_room(&view).0 + 2, 2)] {
            for y in (0..view.h).step_by(2) {
                for x in (-20..view.w + 20).step_by(5) {
                    let (x0, y0, x1, y1) = dory_box(&view, (x, y));
                    let b = (x0 - room.0, y0 - room.1, x1 + room.0, y1 + room.1);
                    let inside = b.0 - glow >= 0 && b.2 + glow < view.w && b.1 >= 0 && b.3 < view.h;
                    let on = inside
                        && (b.1..=b.3).all(|py| {
                            (b.0..=b.2).all(|px| {
                                usize::try_from(py * view.w + px).is_ok_and(|i| !cover[i])
                            })
                        });
                    let want = view.on_sea_row(y - room.1) && view.on_sea_row(y + room.1) && on;
                    assert_eq!(clear(&view, &water, (x, y), room), want, "k{k} {x},{y}");
                }
            }
        }
    }
}

#[test]
fn the_water_keeps_a_bit_a_pixel_of_the_rows_a_dory_reaches_at_most() {
    for view in [View::new(1), View::new(2), View::sized(400, 120)] {
        let water = Water::for_view(&view);
        let w = usize::try_from(view.w).unwrap_or(0);
        // The sea rows, and a box's height less one for the boxes on its first and last row.
        let (_, top, _, bottom) = dory_box(&view, (0, 0));
        let sea = view.bottom - view.hz - 4;
        let rows = usize::try_from(sea + bottom - top).unwrap_or(0);
        assert!(rows < usize::try_from(view.h).unwrap_or(0));
        assert_eq!(
            water.bytes(),
            w.div_ceil(64) * 8 * rows,
            "{}x{}",
            view.w,
            view.h
        );
    }
    assert_eq!(Water::default().bytes(), 0);
}

#[test]
fn a_water_with_no_rows_is_covered_everywhere() {
    let none = Water::default();
    assert!(none.covered((0, 0, 0, 0)));
    assert!(none.covered((10, 10, 20, 20)));
    assert!(!none.covered((2, 2, 1, 1)));
}

#[test]
fn a_box_across_several_words_finds_a_covered_pixel_in_any_of_them() {
    for at in [0, 63, 64, 65, 127, 128, 199] {
        let water = Water::from_rows(200, 0..2, |x, y| x == at && y == 1);
        assert!(water.covered((0, 0, 199, 1)), "{at}");
        assert!(water.covered((at, 1, at, 1)), "{at}");
        assert!(!water.covered((0, 0, 199, 0)), "{at}");
        if at > 0 {
            assert!(!water.covered((0, 0, at - 1, 1)), "{at}");
        }
        if at < 199 {
            assert!(!water.covered((at + 1, 0, 199, 1)), "{at}");
        }
    }
}

#[test]
fn a_row_at_once_answers_as_each_point_does() {
    // A picture's own water, a strip of covered columns narrower than the picture and a
    // scatter of covered pixels; each room the planner uses, and rooms that empty the box.
    let view = View::new(2);
    let scatter = Water::from_rows(view.w - 9, 30..view.h - 4, |x, y| (x * 7 + y * 3) % 23 == 0);
    let strip = Water::from_rows(view.w - 30, 0..view.h, |x, _| (100..104).contains(&x));
    for water in [Water::for_view(&view), scatter, strip, Water::default()] {
        for room in [drift_room(&view), (5, 2), (0, 0), (-20, 0), (0, -20)] {
            for y in -2..view.h + 2 {
                let xs = -30..view.w + 30;
                let each: Vec<bool> = xs
                    .clone()
                    .map(|x| clear(&view, &water, (x, y), room))
                    .collect();
                assert_eq!(
                    clear_row(&view, &water, y, xs, room),
                    each,
                    "{room:?} row {y}"
                );
            }
        }
    }
    let open = Water::from_rows(view.w, 0..view.h, |_, _| false);
    let y = i32::midpoint(view.hz, view.bottom);
    let row = clear_row(&view, &open, y, 0..view.w, (0, 0));
    assert!(row.iter().any(|&c| c) && !row.iter().all(|&c| c));
}
