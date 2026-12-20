//! Tests that `two_colours` gives exactly what the plain form (a scan per pixel, a division per
//! mean, every round run) gives, over seeded random cells and cells made of ties.

use super::*;
use crate::render::octant::split::{ROUNDS, rounded_mean};
use crate::world::rng::Rng;

/// Brightness in thousandths, with the Rec. 601 weights.
fn luma(c: Rgb) -> u32 {
    299 * u32::from(c.r) + 587 * u32::from(c.g) + 114 * u32::from(c.b)
}

/// Squared distance between two colours.
fn dist(a: Rgb, b: Rgb) -> u32 {
    let d = |x: u8, y: u8| u32::from(x.abs_diff(y)).pow(2);
    d(a.r, b.r) + d(a.g, b.g) + d(a.b, b.b)
}

/// The rounded mean of the pixels whose bit in `bits` is `set`; black when there are none. The
/// division the reciprocal multiply must match.
fn mean(px: &[Rgb; 8], bits: u8, set: bool) -> Rgb {
    let mut n = 0u32;
    let mut sum = [0u32; 3];
    for (i, p) in px.iter().enumerate() {
        if (bits >> i & 1 == 1) == set {
            n += 1;
            sum[0] += u32::from(p.r);
            sum[1] += u32::from(p.g);
            sum[2] += u32::from(p.b);
        }
    }
    let ch = |s: u32| u8::try_from((s + n / 2) / n.max(1)).unwrap_or(u8::MAX);
    Rgb::new(ch(sum[0]), ch(sum[1]), ch(sum[2]))
}

/// `two_colours` running exactly `rounds` rounds; with `ROUNDS` it is the reference the
/// early stop must match.
fn fixed_rounds(px: &[Rgb; 8], rounds: usize) -> (u8, Rgb, Rgb) {
    let mut lo = px
        .iter()
        .copied()
        .min_by_key(|&p| luma(p))
        .unwrap_or_default();
    let mut hi = px
        .iter()
        .copied()
        .max_by_key(|&p| dist(p, lo))
        .unwrap_or(lo);
    if hi == lo {
        return (0, lo, lo);
    }
    let mut bits = 0;
    for _ in 0..rounds {
        bits = px
            .iter()
            .enumerate()
            .filter(|(_, p)| dist(**p, hi) < dist(**p, lo))
            .fold(0u8, |acc, (i, _)| acc | 1 << i);
        hi = mean(px, bits, true);
        lo = mean(px, bits, false);
    }
    (bits, hi, lo)
}

/// A colour near `c`: each channel moved by at most `spread`.
fn near(rng: &mut Rng, c: Rgb, spread: u32) -> Rgb {
    let mut ch = |v: u8| {
        let d = i32::try_from(rng.below(2 * spread + 1)).unwrap() - i32::try_from(spread).unwrap();
        u8::try_from((i32::from(v) + d).clamp(0, 255)).unwrap()
    };
    Rgb::new(ch(c.r), ch(c.g), ch(c.b))
}

#[test]
fn stopping_early_changes_no_cell() {
    let mut rng = Rng::new(0x0c7a_0075);
    let mut moved = [0; ROUNDS];
    // An all-same cell and a cell of eight distinct colours, the two extremes of the palette.
    let same = [Rgb::new(9, 8, 7); 8];
    let noise: [Rgb; 8] = std::array::from_fn(|i| {
        let v = u8::try_from(i * 30 + 5).unwrap();
        Rgb::new(v, 255 - v, v / 2 + u8::try_from(i * 7).unwrap())
    });
    for px in [same, noise] {
        assert_eq!(two_colours(&px), fixed_rounds(&px, ROUNDS), "{px:?}");
    }
    for n in 0..100_000u32 {
        let base = Rgb::new(
            u8::try_from(rng.below(256)).unwrap(),
            u8::try_from(rng.below(256)).unwrap(),
            u8::try_from(rng.below(256)).unwrap(),
        );
        // Wide palettes, close shades and near-greys, so that groups move between rounds.
        let spread = [255, 24, 3][n as usize % 3];
        let palette: Vec<Rgb> = (0..2 + rng.below(4))
            .map(|_| near(&mut rng, base, spread))
            .collect();
        let px: [Rgb; 8] = std::array::from_fn(|_| {
            palette[rng.below(u32::try_from(palette.len()).unwrap()) as usize]
        });
        let want = fixed_rounds(&px, ROUNDS);
        assert_eq!(two_colours(&px), want, "{px:?}");
        for (r, m) in moved.iter_mut().enumerate().skip(1) {
            *m += usize::from(fixed_rounds(&px, r) != want);
        }
    }
    // Cells still regroup after one round and after two, so a stop made too soon would show.
    assert!(moved[1] > 500 && moved[2] > 5, "{moved:?}");
}

/// The form `two_colours` had before it was restructured: it stops once the groups repeat.
fn old_two_colours(px: &[Rgb; 8]) -> (u8, Rgb, Rgb) {
    let mut lo = px
        .iter()
        .copied()
        .min_by_key(|&p| luma(p))
        .unwrap_or_default();
    let mut hi = px
        .iter()
        .copied()
        .max_by_key(|&p| dist(p, lo))
        .unwrap_or(lo);
    if hi == lo {
        return (0, lo, lo);
    }
    let mut bits = 0;
    for _ in 0..ROUNDS {
        let next = px
            .iter()
            .enumerate()
            .filter(|(_, p)| dist(**p, hi) < dist(**p, lo))
            .fold(0u8, |acc, (i, _)| acc | 1 << i);
        if next == bits {
            break;
        }
        bits = next;
        hi = mean(px, bits, true);
        lo = mean(px, bits, false);
    }
    (bits, hi, lo)
}

#[test]
fn the_reciprocal_multiply_is_the_rounded_division_for_every_sum() {
    for n in 1..=8u32 {
        for sum in 0..=255 * n {
            let want = u8::try_from((sum + n / 2) / n).unwrap();
            assert_eq!(rounded_mean(sum, n), want, "{sum} / {n}");
        }
    }
    assert_eq!(rounded_mean(0, 0), 0);
}

#[test]
fn cells_of_few_colours_from_a_tiny_palette_split_as_before() {
    let mut rng = Rng::new(0x71e5_0002);
    // Values at both ends and in the middle, so that distances and brightness often tie.
    let levels = [0u8, 1, 2, 100, 128, 254, 255];
    let level = |rng: &mut Rng| levels[rng.below(7) as usize];
    let mut split = [0usize; 2];
    for _ in 0..200_000 {
        let palette: Vec<Rgb> = (0..2 + rng.below(3))
            .map(|_| Rgb::new(level(&mut rng), level(&mut rng), level(&mut rng)))
            .collect();
        let px: [Rgb; 8] = std::array::from_fn(|_| {
            palette[rng.below(u32::try_from(palette.len()).unwrap()) as usize]
        });
        let want = old_two_colours(&px);
        assert_eq!(two_colours(&px), want, "{px:?}");
        split[usize::from(want.0 != 0)] += 1;
    }
    // Most cells split, and some are one colour, so that both returns are checked.
    assert!(split[0] > 100 && split[1] > 100_000, "{split:?}");
}

#[test]
fn of_two_equally_dark_colours_the_first_pixel_found_is_the_darkest() {
    // Both have brightness 3876, so only their order tells which one `lo` is.
    let a = Rgb::new(0, 0, 34);
    let b = Rgb::new(11, 1, 0);
    let a_first = [a, b, b, a, a, b, a, b];
    assert_eq!(two_colours(&a_first), (0b1010_0110, b, a));
    let b_first = [b, a, a, b, b, a, b, a];
    assert_eq!(two_colours(&b_first), (0b1010_0110, a, b));
    for px in [a_first, b_first] {
        assert_eq!(two_colours(&px), old_two_colours(&px));
    }
}

#[test]
fn one_colour_cells_are_pattern_zero_and_that_colour() {
    let same = [Rgb::new(10, 20, 30); 8];
    assert_eq!(two_colours(&same), (0, same[0], same[0]));
}

#[test]
fn the_rounded_mean_of_equal_values_is_that_value() {
    for n in 1..=8u32 {
        for v in 0..=u8::MAX {
            assert_eq!(rounded_mean(u32::from(v) * n, n), v, "{n} x {v}");
        }
    }
}

/// Pairs of different colours: far apart, one unit apart in each channel, close in all three,
/// and equal in brightness.
fn pairs() -> Vec<(Rgb, Rgb)> {
    let c = Rgb::new(100, 150, 200);
    vec![
        (BLACK, WHITE),
        (RED, BLUE),
        (c, Rgb::new(101, 150, 200)),
        (c, Rgb::new(100, 151, 200)),
        (c, Rgb::new(100, 150, 201)),
        (c, Rgb::new(99, 151, 199)),
        (BLACK, Rgb::new(0, 0, 1)),
        (WHITE, Rgb::new(254, 255, 255)),
        // Both weigh 3876 in brightness.
        (Rgb::new(11, 1, 0), Rgb::new(0, 0, 34)),
    ]
}

/// The cell with `b` where `mask` has a bit and `a` elsewhere.
fn two_valued(a: Rgb, b: Rgb, mask: u8) -> [Rgb; 8] {
    std::array::from_fn(|i| if mask >> i & 1 == 1 { b } else { a })
}

#[test]
fn a_cell_of_two_colours_is_those_colours_and_the_pixels_of_one() {
    // Every mask but the empty and full ones: all splits of 1 to 7 pixels, in every place.
    for (a, b) in pairs() {
        for mask in 1..u8::MAX {
            let px = two_valued(a, b, mask);
            let got = two_colours(&px);
            assert_eq!(got, fixed_rounds(&px, ROUNDS), "{px:?}");
            // One round already gives the answer, and it is the two colours themselves.
            assert_eq!(got, fixed_rounds(&px, 1), "{px:?}");
            let (bits, fg, bg) = got;
            assert!(fg != bg && [a, b].contains(&fg) && [a, b].contains(&bg));
            assert_eq!(two_valued(bg, fg, bits), px);
        }
    }
}

/// `c` with channel `channel` one unit up, or down where it cannot go up.
fn one_off(c: Rgb, channel: usize) -> Rgb {
    let mut v = [c.r, c.g, c.b];
    v[channel] = v[channel].checked_add(1).unwrap_or(u8::MAX - 1);
    Rgb::new(v[0], v[1], v[2])
}

#[test]
fn a_third_colour_one_unit_off_is_still_split_in_full() {
    let mut moved = 0;
    for (a, b) in pairs() {
        for mask in 1..u8::MAX {
            for (near, channel) in [a, b]
                .into_iter()
                .flat_map(|c| (0..3).map(move |ch| (c, ch)))
            {
                let third = one_off(near, channel);
                // One pixel off, and two alike, whose equal distances could cancel out.
                for i in 0..8 {
                    for off in [1u8 << i, 1u8 << i | 1u8 << ((i + 3) % 8)] {
                        let mut px = two_valued(a, b, mask);
                        for (j, p) in px.iter_mut().enumerate() {
                            if off >> j & 1 == 1 {
                                *p = third;
                            }
                        }
                        let want = fixed_rounds(&px, ROUNDS);
                        assert_eq!(two_colours(&px), want, "{px:?}");
                        // A mean that is not the colour of the pixel that seeded its group.
                        let lo = px.iter().copied().min_by_key(|&p| luma(p)).unwrap();
                        let hi = px.iter().copied().max_by_key(|&p| dist(p, lo)).unwrap();
                        moved += usize::from(want.0 != 0 && (want.1, want.2) != (hi, lo));
                    }
                }
            }
        }
    }
    // Many of these cells would come out wrong if taken for two colours.
    assert!(moved > 10_000, "{moved}");
}
