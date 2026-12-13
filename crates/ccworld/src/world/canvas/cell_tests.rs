//! Tests of copying one cell's pixels from a canvas of the same size.

use super::*;

/// How many pixels are not black.
fn lit(c: &Canvas) -> usize {
    c.pixels().iter().filter(|p| **p != Rgb::default()).count()
}

#[test]
fn a_cell_copied_from_another_canvas_is_two_by_four_pixels_of_the_same_place() {
    let mut from = Canvas::new(6, 8);
    for y in 0..8 {
        for x in 0..6 {
            from.set(
                x,
                y,
                Rgb::new(
                    10 * u8::try_from(x).unwrap(),
                    10 * u8::try_from(y).unwrap(),
                    7,
                ),
            );
        }
    }
    let mut to = Canvas::new(6, 8);
    to.copy_cell(&from, 1, 1);
    for y in 0..8 {
        for x in 0..6 {
            let inside = (2..4).contains(&x) && (4..8).contains(&y);
            let want = if inside {
                from.get(x, y)
            } else {
                Some(Rgb::default())
            };
            assert_eq!(to.get(x, y), want, "({x}, {y})");
        }
    }
}

#[test]
fn a_cell_is_not_copied_from_a_canvas_of_another_size_or_past_the_edge() {
    let mut from = Canvas::new(6, 8);
    from.rect((0, 0), (5, 7), Rgb::new(9, 8, 7), 256);
    let mut other = Canvas::new(4, 8);
    other.copy_cell(&from, 0, 0);
    assert_eq!(lit(&other), 0);
    let mut high = Canvas::new(6, 4);
    high.copy_cell(&Canvas::new(6, 8), 0, 0);
    assert_eq!(lit(&high), 0);
    let mut to = Canvas::new(6, 8);
    to.copy_cell(&from, 3, 0);
    to.copy_cell(&from, 0, 2);
    assert_eq!(lit(&to), 0);
}
