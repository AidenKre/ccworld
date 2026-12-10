//! Tests for the encoder's palettes, its median cut and its LZW, read back by the independent
//! decoder in `gallery/tests.rs`.

use super::super::tests::{dark_gradient, decode_lzw, errors, grey, noise, parse};
use super::{Palette, encode_gif, histogram, lzw, median_cut, nearest, widest};
use crate::gallery::{Rgb, RgbFrame};

/// A frame of random colours: thousands of them, too many for any 256-entry table to keep
/// within the error bounds.
fn colour_noise(seed: u32) -> RgbFrame {
    let bytes = noise(120 * 20 * 3, seed);
    RgbFrame {
        width: 120,
        height: 20,
        px: bytes
            .chunks(3)
            .map(|c| Rgb::new(c[0], c[1], c[2]))
            .collect(),
    }
}

fn red(r: u8) -> Rgb {
    Rgb::new(r, 0, 0)
}

#[test]
fn encoding_the_same_frames_twice_gives_the_same_bytes() {
    let frames = [dark_gradient(), colour_noise(1), colour_noise(2)];
    let once = encode_gif(&frames, 5);
    assert_eq!(encode_gif(&frames, 5), once);
    let shared = [dark_gradient(), dark_gradient()];
    assert_eq!(encode_gif(&shared, 5), encode_gif(&shared, 5));
}

#[test]
fn frames_no_shared_table_can_cover_get_their_own_and_small_frames_stay_exact() {
    let small = RgbFrame {
        width: 120,
        height: 20,
        px: (0..2400_u16)
            .map(|i| grey(u8::try_from(i % 3).unwrap()))
            .collect(),
    };
    let frames = [colour_noise(1), small.clone(), colour_noise(2)];
    let gif = parse(&encode_gif(&frames, 5));
    assert!(gif.global.is_none());
    assert_eq!(gif.frames[1].colours(&gif), small.px);
    for at in [0, 2] {
        let table = gif.frames[at].local.as_ref().unwrap();
        let shown = gif.frames[at].colours(&gif);
        for (got, want) in shown.iter().zip(&frames[at].px) {
            assert_eq!(nearest(table, *want).1, *got, "nearest entry to {want:?}");
        }
    }
}

#[test]
fn a_small_frame_beside_an_adaptive_global_table_keeps_its_exact_colours() {
    let small = RgbFrame {
        width: 320,
        height: 200,
        px: vec![Rgb::new(200, 7, 99); 320 * 200],
    };
    let frames = [dark_gradient(), small.clone()];
    let gif = parse(&encode_gif(&frames, 5));
    assert!(gif.global.is_some());
    assert!(gif.frames[0].local.is_none());
    assert!(gif.frames[1].local.is_some());
    assert_eq!(gif.frames[1].colours(&gif), small.px);
    let (mean, max) = errors(&gif.frames[0].colours(&gif), &frames[0].px);
    assert!(mean <= 3.0 && max <= 12, "mean {mean}, max {max}");
}

#[test]
fn the_cut_splits_where_the_pixel_count_reaches_half_and_rounds_the_means() {
    let hist = vec![(red(0), 1), (red(10), 1), (red(20), 2), (red(30), 4)];
    assert_eq!(median_cut(hist, 2), [red(13), red(30)]);
    let even = vec![(red(0), 1), (red(10), 1), (red(20), 1), (red(30), 1)];
    assert_eq!(median_cut(even, 2), [red(5), red(25)]);
    let heavy_last = vec![(red(0), 1), (red(10), 5)];
    assert_eq!(
        median_cut(heavy_last, 2),
        [red(0), red(10)],
        "each side keeps one"
    );
    // The second cut is of a box that starts past the first colour.
    let later = vec![(red(0), 6), (red(100), 1), (red(200), 5)];
    assert_eq!(median_cut(later, 3), [red(0), red(100), red(200)]);
}

#[test]
fn the_cut_runs_along_the_widest_channel() {
    let hist = vec![
        (Rgb::new(0, 0, 0), 1),
        (Rgb::new(5, 40, 0), 1),
        (Rgb::new(10, 0, 0), 1),
    ];
    let want = [Rgb::new(5, 0, 0), Rgb::new(5, 40, 0)];
    assert_eq!(median_cut(hist, 2), want);
}

#[test]
fn the_earliest_of_equally_wide_boxes_is_cut_first() {
    let (a, b) = (Rgb::new(0, 0, 0), Rgb::new(0, 0, 10));
    let (c, d) = (Rgb::new(100, 0, 0), Rgb::new(100, 0, 10));
    // Given out of order, so the sort and its tie on red decide the boxes.
    let hist = vec![(d, 1), (c, 1), (b, 1), (a, 1)];
    assert_eq!(median_cut(hist, 3), [a, Rgb::new(100, 0, 5), b]);
}

#[test]
fn the_cut_stops_once_every_box_holds_one_colour() {
    let hist = vec![(red(9), 5), (grey(3), 1), (red(1), 2)];
    let mut got = median_cut(hist, 256);
    got.sort_unstable_by_key(|c| (c.r, c.g, c.b));
    assert_eq!(got, [red(1), grey(3), red(9)]);
    assert_eq!(median_cut(vec![(grey(4), 3)], 256), [grey(4)]);
}

#[test]
fn widest_names_the_channel_with_the_largest_spread_the_lower_on_a_tie() {
    let pair = |a: Rgb, b: Rgb| widest(&[(a, 1), (b, 1)]);
    assert_eq!(pair(grey(0), Rgb::new(10, 10, 0)), (0, 10));
    assert_eq!(pair(grey(0), Rgb::new(5, 10, 10)), (1, 10));
    assert_eq!(pair(grey(1), Rgb::new(1, 1, 4)), (2, 3));
    assert_eq!(pair(grey(7), grey(7)), (0, 0));
}

#[test]
fn nearest_takes_the_closest_entry_and_the_lowest_on_a_tie() {
    let table = [grey(0), grey(10), Rgb::new(0, 0, 200)];
    assert_eq!(nearest(&table, grey(5)), (0, grey(0)));
    assert_eq!(nearest(&table, grey(6)), (1, grey(10)));
    let blue = Rgb::new(0, 0, 150);
    assert_eq!(nearest(&table, blue), (2, Rgb::new(0, 0, 200)));
}

#[test]
fn the_adaptive_table_passes_at_the_bounds_and_fails_past_them() {
    let ok = |px: &[Rgb]| Palette::adaptive(&[px], 1).1;
    let mut max_12 = vec![grey(13); 15];
    max_12.push(grey(0));
    assert!(ok(&max_12), "one pixel 12 off, a mean under 2");
    let mut max_13 = vec![grey(14); 15];
    max_13.push(grey(0));
    assert!(!ok(&max_13), "one pixel 13 off");
    assert!(ok(&[red(0), red(6)]), "a mean of 3 in red");
    assert!(!ok(&[red(0), red(8)]), "a mean of 4 in red alone");
    let weighted = [red(0), red(9), red(9), red(9)];
    assert!(!ok(&weighted), "errors 7 and three of 2 average 3.25");
    let (palette, _) = Palette::adaptive(&[&[red(0), red(6)], &[red(6)]], 1);
    assert_eq!(palette.colours, [red(4)]);
    assert_eq!(palette.indices(&[red(0), red(6), red(1)]), [0, 0, 0]);
}

#[test]
fn a_noise_frame_resets_the_table_and_still_round_trips() {
    let px: Vec<Rgb> = noise(300 * 20, 7).into_iter().map(grey).collect();
    let frame = RgbFrame {
        width: 300,
        height: 20,
        px,
    };
    let gif = parse(&encode_gif(std::slice::from_ref(&frame), 5));
    assert_eq!(gif.frames[0].colours(&gif), frame.px);
    let stream = lzw(&noise(6000, 7));
    let clears = count_clears(&stream);
    assert!(
        clears >= 2,
        "expected a reset after the first clear, saw {clears} clears"
    );
}

/// Clear codes in an LZW stream, counted by decoding it with widths tracked.
fn count_clears(data: &[u8]) -> usize {
    let mut seen = 0;
    let mut width = 9;
    let (mut pos, mut size, mut first) = (0, 258, true);
    loop {
        let code: usize = (0..width).fold(0, |acc, i| {
            acc | usize::from(data[(pos + i) / 8] >> ((pos + i) % 8) & 1) << i
        });
        pos += width;
        match code {
            256 => (seen, width, size, first) = (seen + 1, 9, 258, true),
            257 => return seen,
            _ if first => first = false,
            _ => {
                size += 1;
                if size == 1 << width && width < 12 {
                    width += 1;
                }
            }
        }
    }
}

#[test]
fn lzw_round_trips_every_length_across_the_code_width_steps() {
    let data = noise(1300, 3);
    // Every length up to here ends once with the table just short of, at and past each of
    // the widths 10 and 11, where the last code and the end code are easiest to get wrong.
    for len in 0..=1300 {
        let slice = &data[..len];
        assert_eq!(decode_lzw(&lzw(slice)), slice, "length {len}");
    }
    let runs: Vec<u8> = (0..5000_u16)
        .map(|i| (i / 7 % 5).to_le_bytes()[0])
        .collect();
    assert_eq!(decode_lzw(&lzw(&runs)), runs);
}

#[test]
fn lzw_of_nothing_is_clear_then_end() {
    // 256 and 257 in nine bits each, least significant bit first.
    assert_eq!(lzw(&[]), [0x00, 0x03, 0x02]);
    assert_eq!(decode_lzw(&lzw(&[])), Vec::<u8>::new());
}

#[test]
fn the_histogram_counts_each_colour_over_runs_and_frames() {
    let (a, b) = (grey(1), grey(9));
    let first = [a, a, a, b, b, a];
    let second = [b, a];
    let out = histogram(&[&first, &second, &[]]);
    assert_eq!(out, [(a, 5), (b, 3)]);
}

#[test]
fn nearest_sums_the_squared_distance_of_all_three_channels() {
    // Each channel alone would rank the table differently from their sum.
    let table = [Rgb::new(3, 3, 3), Rgb::new(0, 0, 5), Rgb::new(4, 0, 0)];
    assert_eq!(nearest(&table, Rgb::new(0, 0, 0)), (2, Rgb::new(4, 0, 0)));
    assert_eq!(nearest(&table, Rgb::new(2, 2, 2)), (0, Rgb::new(3, 3, 3)));
    let table = [Rgb::new(0, 2, 2), Rgb::new(2, 0, 0)];
    assert_eq!(nearest(&table, Rgb::new(0, 0, 0)), (1, Rgb::new(2, 0, 0)));
    let table = [Rgb::new(2, 2, 0), Rgb::new(0, 0, 3)];
    assert_eq!(nearest(&table, Rgb::new(0, 0, 0)), (0, Rgb::new(2, 2, 0)));
}
