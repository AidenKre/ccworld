//! Tests that `two_colours` stopping once its groups settle gives exactly what running every
//! round gives, over seeded random cells.

use super::*;
use crate::world::rng::Rng;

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
