use ccworld_term::Rgb;

use super::super::super::backdrop::paint_sky_and_sea;
use super::super::super::fixed::fx;
use super::super::super::geo::View;
use super::super::Canvas;
use super::Packed;

fn packed(canvas: &Canvas) -> Packed {
    let mut p = Packed::default();
    p.pack(canvas);
    p
}

fn grey(v: u8) -> Rgb {
    Rgb::new(v, v, v)
}

#[test]
fn a_painted_sea_comes_back_pixel_for_pixel_with_far_fewer_runs() {
    for view in [View::new(1), View::sized(30, 12), View::sized(144, 48)] {
        for step in [0, 4, 8, 100, 1_000] {
            let mut sea = Canvas::new(view.w, view.h);
            paint_sky_and_sea(&mut sea, &view, fx(step));
            let p = packed(&sea);
            assert!(p.to_canvas() == sea, "{}x{} step {step}", view.w, view.h);
            assert!(p.len() * 2 < sea.pixels().len(), "{} runs", p.len());
        }
    }
}

#[test]
fn a_run_goes_over_the_end_of_a_row_and_each_change_of_colour_starts_one() {
    let mut c = Canvas::new(4, 3);
    assert_eq!(packed(&c).len(), 1);
    c.set(1, 1, grey(9));
    c.set(2, 1, grey(9));
    c.set(3, 2, grey(7));
    let p = packed(&c);
    assert_eq!(p.len(), 4);
    assert_eq!(p.to_canvas(), c);
}

#[test]
fn a_stretch_of_more_than_255_pixels_is_cut_into_runs_and_comes_back_whole() {
    let mut c = Canvas::new(100, 10);
    assert_eq!(packed(&c).len(), 4);
    c.set(99, 9, grey(1));
    let p = packed(&c);
    assert_eq!(p.len(), 5);
    assert_eq!(p.to_canvas(), c);
    let rows = Canvas::new(255, 2);
    assert_eq!(packed(&rows).len(), 2);
    assert_eq!(packed(&rows).to_canvas(), rows);
}

#[test]
fn a_canvas_with_no_pixels_packs_to_nothing() {
    for (w, h) in [(0, 0), (5, 0), (0, 5), (-3, 2)] {
        let c = Canvas::new(w, h);
        let p = packed(&c);
        assert_eq!(p.len(), 0);
        assert_eq!(p.to_canvas(), c);
    }
}

#[test]
fn unpacking_writes_every_pixel_over_what_was_there() {
    let mut c = Canvas::new(6, 5);
    for i in 0..30 {
        c.set(i % 6, i / 6, grey(u8::try_from(i * 7 % 5).unwrap_or(0)));
    }
    let p = packed(&c);
    let mut dirty = Canvas::new(6, 5);
    for y in 0..5 {
        for x in 0..6 {
            dirty.set(x, y, Rgb::new(200, 1, 2));
        }
    }
    assert!(p.unpack_into(&mut dirty));
    assert_eq!(dirty, c);
}

#[test]
fn a_canvas_of_another_size_is_left_alone() {
    let p = packed(&Canvas::new(4, 4));
    let mut other = Canvas::new(4, 3);
    other.set(0, 0, grey(5));
    let before = other.clone();
    assert!(!p.unpack_into(&mut other));
    assert_eq!(other, before);
    let mut taller = Canvas::new(3, 4);
    assert!(!p.unpack_into(&mut taller));
    assert!(!Packed::default().unpack_into(&mut Canvas::new(1, 1)));
}

#[test]
fn packing_again_forgets_the_old_runs_and_keeps_the_room() {
    let mut busy = Canvas::new(8, 8);
    for i in 0..64 {
        busy.set(i % 8, i / 8, grey(u8::try_from(i % 2).unwrap_or(0)));
    }
    let mut p = packed(&busy);
    let room = p.runs.capacity();
    assert!(room >= 64);
    let plain = Canvas::new(8, 8);
    p.pack(&plain);
    assert_eq!(p.len(), 1);
    assert_eq!(p.to_canvas(), plain);
    assert!(p.runs.capacity() >= room);
    p.pack(&busy);
    assert_eq!(p.to_canvas(), busy);
    assert_eq!(p.runs.capacity(), room);
}

#[test]
fn the_rows_from_one_down_are_written_and_the_rows_above_it_are_not() {
    let mut c = Canvas::new(7, 6);
    for i in 0..42 {
        c.set(i % 7, i / 7, grey(u8::try_from(i / 3).unwrap_or(0)));
    }
    let p = packed(&c);
    let dirty = Rgb::new(250, 0, 3);
    for row in [-2, 0, 1, 3, 5, 6, 9] {
        let mut got = Canvas::new(7, 6);
        for i in 0..42 {
            got.set(i % 7, i / 7, dirty);
        }
        assert!(p.unpack_rows_from(&mut got, row));
        for (i, (g, w)) in got.pixels().iter().zip(c.pixels()).enumerate() {
            let want = if i / 7 >= usize::try_from(row.max(0)).unwrap_or(0) {
                *w
            } else {
                dirty
            };
            assert_eq!(*g, want, "row {row} pixel {i}");
        }
    }
    assert!(!p.unpack_rows_from(&mut Canvas::new(7, 5), 1));
}

#[test]
fn canvases_of_every_small_size_come_back_whole_whatever_their_runs() {
    for n in 1..=200 {
        for step in [1_i32, 2, 3, 5, 63, 64, 65] {
            let mut c = Canvas::new(n, 1);
            for x in 0..n {
                c.set(x, 0, grey(u8::try_from(x / step % 251).unwrap_or(0)));
            }
            let p = packed(&c);
            assert!(p.to_canvas() == c, "{n} {step}");
            assert_eq!(i32::try_from(p.len()).unwrap_or(0), (n + step - 1) / step);
        }
    }
}

/// `canvas` with its state named, as a whole copy leaves it: a write of single pixels names
/// nothing, and then no copy of it takes a part back.
fn named(mut canvas: Canvas) -> Canvas {
    let copy = canvas.clone();
    canvas.copy_from(&copy);
    canvas
}

/// A tracked canvas of the size of `base`, last copied from it.
fn matched_to(base: &Canvas) -> Canvas {
    let mut c = Canvas::new(base.width(), base.height());
    c.track();
    assert!(c.copy_from(base));
    c
}

#[test]
fn rows_unpacked_into_a_tracked_canvas_are_put_back_by_the_next_copy_from_its_base() {
    let sea = Canvas::new(16, 8);
    let mut base = Canvas::new(16, 8);
    base.set(3, 6, grey(9));
    base.set(12, 7, grey(5));
    let base = named(base);
    let mut c = matched_to(&base);
    let seen = c.take_changes();
    packed(&sea).unpack_rows_from(&mut c, 5);
    assert_ne!(c, base, "the rows were written");
    // The blocks of the rows written are changed for an encoder, and the rows above are not.
    let changes = c.changes(seen).expect("the canvas tracks");
    assert!(changes.block(1, 0) && changes.block(1, 1));
    assert!(!changes.block(0, 0) && !changes.block(0, 1));
    assert!(c.copy_from(&base));
    assert_eq!(c, base);
}

#[test]
fn a_tracked_canvas_unpacked_whole_is_put_back_whole() {
    let sea = Canvas::new(16, 8);
    let mut base = Canvas::new(16, 8);
    base.set(0, 0, grey(9));
    base.set(15, 7, grey(5));
    let base = named(base);
    let mut c = matched_to(&base);
    packed(&sea).unpack_into(&mut c);
    assert!(c.copy_from(&base));
    assert_eq!(c, base);
}

#[test]
fn a_base_unpacked_over_is_not_taken_for_the_state_a_copy_of_it_was_made_in() {
    let mut base = Canvas::new(16, 8);
    base.set(3, 3, grey(9));
    let mut base = named(base);
    let mut c = matched_to(&base);
    let mut other = Canvas::new(16, 8);
    other.set(8, 1, grey(4));
    packed(&other).unpack_into(&mut base);
    assert!(c.copy_from(&base));
    assert_eq!(c, other);
}
