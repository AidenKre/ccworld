//! Tests of the layer: the runs it keeps, and that laying it down is pasting its pixels.

use ccworld_term::Rgb;

use super::*;
use crate::world::canvas::Canvas;

const RED: Rgb = Rgb::new(255, 0, 0);
const BLUE: Rgb = Rgb::new(0, 0, 255);

/// A hand-made picture of `w` x `h` pixels from a small linear congruential generator: about
/// half covered, in two colours so that runs form.
fn picture(w: i32, h: i32, mut seed: u32) -> Vec<Option<Rgb>> {
    (0..w * h)
        .map(|_| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            match (seed >> 16) % 4 {
                0 | 1 => None,
                2 => Some(RED),
                _ => Some(BLUE),
            }
        })
        .collect()
}

#[test]
fn runs_join_pixels_of_one_colour_and_stop_at_gaps_and_row_ends() {
    let (r, b) = (Some(RED), Some(BLUE));
    let pixels = [r, r, None, r, b, b, /* row 2 */ r, r, r, None, None, b];
    let layer = Layer::from_pixels(pixels, 6);
    let runs: Vec<_> = layer.runs().collect();
    assert_eq!(
        runs,
        [
            (0, 0, 2, RED),
            (0, 3, 1, RED),
            (0, 4, 2, BLUE),
            (1, 0, 3, RED),
            (1, 5, 1, BLUE)
        ]
    );
}

#[test]
fn a_run_does_not_carry_over_a_row_end() {
    let layer = Layer::from_pixels([Some(RED), Some(RED), Some(RED), Some(RED)], 2);
    let runs: Vec<_> = layer.runs().collect();
    assert_eq!(runs, [(0, 0, 2, RED), (1, 0, 2, RED)]);
}

#[test]
fn a_layer_that_covers_nothing_or_has_no_width_is_empty() {
    assert!(Layer::from_pixels([None, None, None], 3).is_empty());
    assert!(Layer::from_pixels([Some(RED)], 0).is_empty());
    assert!(Layer::from_pixels([Some(RED)], -4).is_empty());
    assert!(Layer::from_pixels(Vec::new(), 5).is_empty());
    assert_eq!(Layer::from_pixels([None, None], 2), Layer::default());
    assert_eq!(Layer::default().runs().count(), 0);
    assert!(!Layer::from_pixels([None, Some(RED)], 2).is_empty());
}

#[test]
fn a_partial_last_row_counts_and_empty_rows_keep_their_place() {
    let layer = Layer::from_pixels([None, None, None, None, Some(RED)], 2);
    let runs: Vec<_> = layer.runs().collect();
    assert_eq!(runs, [(2, 0, 1, RED)]);
}

#[test]
fn laying_a_layer_equals_pasting_its_pixels_at_every_offset() {
    let (w, h) = (13, 9);
    for seed in 0..6 {
        let pixels = picture(w, h, seed);
        let layer = Layer::from_pixels(pixels.iter().copied(), w);
        for at in [
            (0, 0),
            (3, 2),
            (-4, -3),
            (9, 6),
            (-20, 0),
            (0, -20),
            (30, 30),
            (i32::MAX, 0),
            (0, i32::MAX),
            (i32::MIN, i32::MIN),
        ] {
            let mut pasted = Canvas::new(20, 14);
            let mut laid = pasted.clone();
            pasted.paste(&pixels, w, at);
            laid.lay(&layer, at);
            assert_eq!(laid, pasted, "seed {seed} at {at:?}");
        }
    }
}

#[test]
fn laying_a_layer_over_a_smaller_canvas_clips_every_run() {
    let layer = Layer::from_pixels(picture(13, 9, 5), 13);
    let mut small = Canvas::new(5, 4);
    let mut pasted = Canvas::new(5, 4);
    small.lay(&layer, (-1, 1));
    pasted.paste(&picture(13, 9, 5), 13, (-1, 1));
    assert_eq!(small, pasted);
    let mut none = Canvas::new(0, 0);
    none.lay(&layer, (0, 0));
    assert_eq!(none.pixels().len(), 0);
}
