//! Tests of the cells kept from under a drawing, and of the picture read through them.

use super::*;

/// A canvas `w` x `h` whose pixel at (x, y) is told by its place.
fn graded(w: i32, h: i32) -> Canvas {
    let mut c = Canvas::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let at = |n: i32| u8::try_from(n % 256).unwrap();
            c.set(x, y, Rgb::new(at(x * 9 + 1), at(y * 13 + 2), at(x + y)));
        }
    }
    c
}

/// What `under` holds of cell (`col`, `row`) as a canvas of `w` x `h` with only that cell
/// drawn; `None` when the cell is not kept.
fn restored(under: &Under, (w, h): (i32, i32), (col, row): (usize, usize)) -> Option<Canvas> {
    let mut canvas = Canvas::new(w, h);
    under.restore(&mut canvas, col, row).then_some(canvas)
}

#[test]
fn a_kept_cell_is_restored_as_its_eight_pixels_in_their_place_and_an_unkept_one_is_not() {
    let c = graded(6, 8);
    let mut u = Under::default();
    u.begin(3, 2);
    u.keep(&c, 1, 1);
    u.seal();
    let back = restored(&u, (6, 8), (1, 1)).unwrap();
    for y in 0..8 {
        for x in 0..6 {
            let inside = (2..4).contains(&x) && (4..8).contains(&y);
            assert_eq!(
                back.get(x, y),
                inside
                    .then(|| c.get(x, y).unwrap())
                    .or(Some(Rgb::default()))
            );
        }
    }
    assert_eq!(restored(&u, (6, 8), (0, 0)), None);
    assert_eq!(restored(&u, (6, 8), (2, 1)), None);
}

#[test]
fn a_cell_is_kept_as_it_was_the_first_time_and_cells_may_come_in_any_order() {
    let mut c = graded(8, 8);
    let first = c.clone();
    let mut u = Under::default();
    u.begin(4, 2);
    for (col, row) in [(3, 1), (0, 0), (2, 1)] {
        u.keep(&c, col, row);
    }
    c.set(0, 0, Rgb::new(1, 2, 3));
    u.keep(&c, 0, 0);
    u.seal();
    for (col, row) in [(3, 1), (0, 0), (2, 1)] {
        let mut back = Canvas::new(8, 8);
        assert!(u.restore(&mut back, col, row));
        let mut want = Canvas::new(8, 8);
        want.copy_cell(&first, col, row);
        assert_eq!(back, want, "cell {col},{row}");
    }
    assert!(!u.restore(&mut c, 1, 0));
}

#[test]
fn a_cell_outside_the_picture_is_not_kept() {
    let c = graded(4, 4);
    let mut u = Under::default();
    u.begin(2, 1);
    u.keep(&c, 5, 3);
    u.seal();
    assert_eq!(restored(&u, (4, 4), (5, 3)), None);
    assert_eq!(restored(&u, (4, 4), (1, 0)), None);
    u.keep(&c, 0, 1);
    assert_eq!(
        restored(&u, (4, 4), (0, 1)),
        None,
        "the picture has one row of cells"
    );
}

#[test]
fn the_picture_read_through_the_kept_cells_is_the_picture_before_the_drawing() {
    let before = graded(10, 12);
    let mut canvas = before.clone();
    let mut u = Under::default();
    u.begin(5, 3);
    for (from, to) in [((1, 1), (6, 5)), ((4, 3), (9, 11)), ((0, 0), (9, 0))] {
        for row in (from.1 / 4)..=(to.1 / 4) {
            for col in (from.0 / 2)..=(to.0 / 2) {
                u.keep(
                    &canvas,
                    usize::try_from(col).unwrap(),
                    usize::try_from(row).unwrap(),
                );
            }
        }
        canvas.rect(from, to, Rgb::new(200, 10, 10), 128);
    }
    u.seal();
    assert_ne!(canvas, before);
    let mut over = Over::new(&mut canvas, &mut u);
    assert_eq!(over.get(10, 0), None);
    for y in 0..12 {
        for x in 0..10 {
            assert_eq!(over.get(x, y), before.get(x, y), "{x},{y}");
        }
    }
    over.set(5, 3, Rgb::new(7, 7, 7));
    over.blend(5, 3, Rgb::new(100, 100, 100), 256);
    over.blend(7, 6, Rgb::new(200, 0, 0), 128);
    over.set(0, 11, Rgb::new(5, 5, 5));
    assert_eq!(over.get(5, 3), Some(Rgb::new(100, 100, 100)));
    assert_eq!(
        over.get(7, 6),
        Some(mix(before.get(7, 6).unwrap(), Rgb::new(200, 0, 0), 128))
    );
    assert_eq!(over.get(0, 11), Some(Rgb::new(5, 5, 5)));
    assert_eq!(over.get(-1, 0), None);
}

#[test]
fn drawing_through_the_picture_changes_a_kept_cell_and_not_the_canvas_under_it() {
    let mut canvas = graded(6, 8);
    let mut u = Under::default();
    u.begin(3, 2);
    u.keep(&canvas, 0, 0);
    u.seal();
    let drawn = canvas.clone();
    let mut over = Over::new(&mut canvas, &mut u);
    over.set(1, 3, Rgb::new(1, 1, 1));
    over.blend(0, 0, Rgb::new(255, 255, 255), 256);
    over.set(2, 0, Rgb::new(2, 2, 2));
    assert_eq!(canvas.get(1, 3), drawn.get(1, 3));
    assert_eq!(canvas.get(0, 0), drawn.get(0, 0));
    assert_eq!(canvas.get(2, 0), Some(Rgb::new(2, 2, 2)));
    let mut back = graded(6, 8);
    assert!(u.restore(&mut back, 0, 0));
    assert_eq!(back.get(1, 3), Some(Rgb::new(1, 1, 1)));
    assert_eq!(back.get(0, 0), Some(Rgb::new(255, 255, 255)));
}

#[test]
fn cells_kept_in_any_order_across_many_words_are_each_restored_and_the_rest_are_not() {
    let (across, down) = (30, 10);
    let c = graded(60, 40);
    let mut u = Under::default();
    u.begin(across, down);
    let kept = [
        (29, 9),
        (0, 0),
        (3, 2),
        (4, 2),
        (5, 2),
        (0, 9),
        (17, 3),
        (29, 0),
        (3, 2),
    ];
    for (col, row) in kept {
        u.keep(&c, col, row);
    }
    u.seal();
    for row in 0..down {
        for col in 0..across {
            let mut back = Canvas::new(60, 40);
            let got = u.restore(&mut back, col, row);
            assert_eq!(got, kept.contains(&(col, row)), "cell {col},{row}");
            if got {
                let mut want = Canvas::new(60, 40);
                want.copy_cell(&c, col, row);
                assert_eq!(back, want, "cell {col},{row}");
            }
        }
    }
}

#[test]
fn a_cell_cut_by_the_bottom_of_the_picture_is_kept_with_black_below_it() {
    let c = graded(4, 6);
    let mut u = Under::default();
    u.begin(2, 2);
    u.keep(&c, 1, 1);
    u.seal();
    let mut back = Canvas::new(4, 8);
    assert!(u.restore(&mut back, 1, 1));
    assert_eq!(back.get(2, 4), c.get(2, 4));
    assert_eq!(back.get(3, 5), c.get(3, 5));
    assert_eq!(back.get(2, 6), Some(Rgb::default()));
    assert_eq!(back.get(3, 7), Some(Rgb::default()));
}

#[test]
fn a_restored_cell_is_noted_as_written_on_a_canvas_that_tracks() {
    let before = graded(40, 16);
    let mut u = Under::default();
    u.begin(20, 4);
    u.keep(&before, 5, 2);
    u.seal();
    let mut canvas = Canvas::new(40, 16);
    canvas.track();
    let seen = canvas.take_changes();
    assert!(u.restore(&mut canvas, 5, 2));
    let changes = canvas.changes(seen).unwrap();
    // Cell column 5 lies in block 1 of 4 cells; cell row 2 is the third row of blocks.
    for row in 0..4 {
        for block in 0..5 {
            assert_eq!(
                changes.block(row, block),
                (row, block) == (2, 1),
                "{row},{block}"
            );
        }
    }
}
