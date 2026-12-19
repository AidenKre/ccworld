//! Tests of what a repaint keeps of the paint before it.

use ccworld_term::Rgb;

use super::*;

fn drawn(x: i32, y: i32, alpha: u16) -> Drawn {
    Drawn {
        x,
        y,
        colour: Rgb::new(255, 255, 255),
        alpha,
        tall: false,
    }
}

#[test]
fn a_flake_that_is_not_drawn_or_too_faint_to_show_is_seen_as_nothing() {
    assert_eq!(Seen::of(None), Seen::default());
    assert_eq!(Seen::of(Some(drawn(5, 6, 0))), Seen::default());
    assert_eq!(
        Seen::of(Some(drawn(5, 6, 80))),
        Seen {
            x: 5,
            y: 6,
            alpha: 80
        }
    );
}

#[test]
fn flakes_in_other_places_or_of_other_strengths_are_seen_as_different() {
    let at = Seen::of(Some(drawn(5, 6, 80)));
    assert_ne!(at, Seen::of(Some(drawn(6, 6, 80))));
    assert_ne!(at, Seen::of(Some(drawn(5, 7, 80))));
    assert_ne!(at, Seen::of(Some(drawn(5, 6, 79))));
    assert_eq!(at, Seen::of(Some(drawn(5, 6, 80))));
}

#[test]
fn a_marked_pixel_is_marked_and_no_other_is() {
    let mut marks = Marks::new(70, 3);
    for (x, y) in [(0, 0), (63, 0), (64, 0), (69, 2), (5, 1)] {
        assert!(!marks.is_set(x, y));
        marks.set(x, y);
    }
    let set = (0..3)
        .flat_map(|y| (0..70).map(move |x| (x, y)))
        .filter(|&(x, y)| marks.is_set(x, y))
        .collect::<Vec<_>>();
    assert_eq!(set, [(0, 0), (63, 0), (64, 0), (5, 1), (69, 2)]);
}

#[test]
fn a_pixel_outside_the_picture_is_never_marked() {
    let mut marks = Marks::new(70, 3);
    for (x, y) in [(-1, 0), (0, -1), (70, 0), (0, 3), (70, 3), (i32::MAX, 1)] {
        marks.set(x, y);
        assert!(!marks.is_set(x, y), "{x},{y}");
    }
    assert!(marks.bits.iter().all(|&word| word == 0));
}

#[test]
fn a_reset_picture_of_the_same_size_has_no_pixel_marked_and_keeps_its_bits() {
    let mut marks = Marks::new(130, 4);
    for (x, y) in [(0, 0), (64, 0), (129, 3), (64, 0), (1, 1)] {
        marks.set(x, y);
    }
    let bits = marks.bits.as_ptr();
    marks.reset(130, 4);
    assert!(
        (0..4).all(|y| (0..130).all(|x| !marks.is_set(x, y))),
        "a mark outlived the reset"
    );
    assert_eq!(marks.bits.as_ptr(), bits);
    marks.set(129, 3);
    assert!(marks.is_set(129, 3));
    assert!(!marks.is_set(0, 0));
}

#[test]
fn a_reset_to_another_size_is_a_new_picture() {
    let mut marks = Marks::new(70, 3);
    marks.set(69, 2);
    marks.reset(10, 2);
    assert_eq!(marks.bits.len(), 1);
    assert!(!marks.is_set(9, 1));
    marks.set(9, 1);
    assert!(marks.is_set(9, 1));
    assert!(!marks.is_set(69, 2));
}

#[test]
fn a_word_marked_twice_is_cleared_once_and_untouched_words_stay_zero() {
    let mut marks = Marks::new(128, 2);
    marks.set(3, 0);
    marks.set(4, 0);
    assert_eq!(marks.used, [0]);
    marks.reset(128, 2);
    assert_eq!(marks.used.len(), 0);
    assert!(marks.bits.iter().all(|&word| word == 0));
}
