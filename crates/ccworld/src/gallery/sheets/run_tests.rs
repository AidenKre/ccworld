//! Tests for the run-length counting and the crop box of the colour sheets.

use super::super::{Rgb, RgbFrame};
use super::{Crop, count_run_lengths, crop_box};

const A: Rgb = Rgb::new(0, 0, 0);
const B: Rgb = Rgb::new(255, 0, 0);
const C: Rgb = Rgb::new(0, 255, 16);

fn frame(w: u16, px: &[Rgb]) -> RgbFrame {
    RgbFrame {
        width: w,
        height: u16::try_from(px.len()).unwrap_or(0) / w,
        px: px.to_vec(),
    }
}

#[test]
fn run_lengths_add_up_per_colour_across_runs() {
    let mut counts = std::collections::HashMap::new();
    count_run_lengths(&mut counts, &[A, A, A, B, B, A, C]);
    count_run_lengths(&mut counts, &[]);
    assert_eq!(counts.len(), 3);
    assert_eq!((counts[&A], counts[&B], counts[&C]), (4, 2, 1));
}

#[test]
fn the_crop_is_the_foreground_box_plus_one_pixel() {
    // 6 x 5, one lit pixel at (3, 2).
    let mut px = vec![A; 30];
    px[2 * 6 + 3] = B;
    let f = frame(6, &px);
    assert_eq!(
        crop_box(&[&f], A),
        Crop {
            x0: 2,
            y0: 1,
            x1: 5,
            y1: 4
        }
    );
}

#[test]
fn the_crop_spans_the_lit_pixels_of_several_rows() {
    // 7 x 6: lit at (4, 1) and (2, 3); the box is columns 2..=4, rows 1..=3, grown by one.
    let mut px = vec![A; 42];
    px[7 + 4] = B;
    px[3 * 7 + 2] = B;
    let f = frame(7, &px);
    assert_eq!(
        crop_box(&[&f], A),
        Crop {
            x0: 1,
            y0: 0,
            x1: 6,
            y1: 5
        }
    );
}
