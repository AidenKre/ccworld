//! Tests that `two_colours` stopping once its groups settle gives exactly what running every
//! round gives, over seeded random cells.

use super::*;
use crate::world::rng::Rng;

/// The rounded mean of the pixels whose bit in `bits` is `set`; black when there are none. The
/// walk-per-group form `means` must match.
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

#[test]
fn one_walk_gives_the_means_of_both_groups_for_every_grouping() {
    let mut rng = Rng::new(0x3ea5_0001);
    for _ in 0..2_000 {
        let px: [Rgb; 8] = std::array::from_fn(|_| {
            Rgb::new(
                u8::try_from(rng.below(256)).unwrap(),
                u8::try_from(rng.below(256)).unwrap(),
                u8::try_from(rng.below(256)).unwrap(),
            )
        });
        for bits in 0..=u8::MAX {
            assert_eq!(
                means(&px, bits),
                (mean(&px, bits, true), mean(&px, bits, false)),
                "{px:?} {bits:#010b}"
            );
        }
    }
}
