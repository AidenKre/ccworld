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
