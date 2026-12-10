//! Tests of the snowfall's flake counts: the art's at 272 x 160 pixels, in proportion to the
//! picture's area elsewhere.

use super::*;

#[test]
fn a_picture_of_272_by_160_pixels_has_the_art_s_flakes() {
    assert_eq!(flake_counts(&View::sized(136, 40)), (240, 10));
}

#[test]
fn a_picture_one_and_a_half_times_as_wide_has_one_and_a_half_times_the_flakes() {
    let wide = View::sized(204, 40);
    assert_eq!((wide.w, wide.h), (408, 160));
    assert_eq!(flake_counts(&wide), (360, 15));
}

#[test]
fn flakes_follow_the_area() {
    assert_eq!(flake_counts(&View::sized(272, 80)), (960, 40));
    assert_eq!(flake_counts(&View::sized(408, 120)), (2160, 90));
    assert_eq!(flake_counts(&View::new(2)), (960, 40));
}

#[test]
fn a_tiny_picture_has_no_flakes() {
    let view = View::sized(1, 1);
    assert_eq!(flake_counts(&view), (0, 0));
}

#[test]
fn past_the_full_density_area_the_flakes_stop_growing() {
    // 540 x 160 cells is 1080 x 640 pixels, the full-density area: 240 and 10 times 691,200
    // over 43,520.
    let full = (3811, 158);
    assert_eq!(flake_counts(&View::sized(540, 160)), full);
    assert_eq!(flake_counts(&View::sized(680, 200)), full);
    assert_eq!(flake_counts(&View::sized(1000, 400)), full);
    assert_eq!(flake_counts(&View::sized(536, 160)), (3783, 157));
}
