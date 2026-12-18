//! `run_ends` must set the bits that comparing the pixels one pair at a time sets, and a
//! pack made with it must hold the runs that such a pack held.

use ccworld_term::Rgb;

use super::super::Canvas;
use super::{BLOCK, LONGEST, Packed, Run, run_ends};

/// A repeatable stream of numbers.
pub(in super::super) struct Lcg(pub(in super::super) u64);

impl Lcg {
    pub(in super::super) fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((self.0 >> 33) % u64::try_from(n.max(1)).unwrap()).unwrap()
    }
}

/// Colours that differ from each other in one bit of one channel, and in all.
const PALETTE: [Rgb; 5] = [
    Rgb::new(10, 20, 30),
    Rgb::new(10, 20, 31),
    Rgb::new(10, 21, 30),
    Rgb::new(11, 20, 30),
    Rgb::new(200, 100, 50),
];

/// `len` pixels in stretches of one of the colours, 1 to 400 pixels long, some of them one.
pub(in super::super) fn stretches(dice: &mut Lcg, len: usize) -> Vec<Rgb> {
    let mut px = Vec::with_capacity(len);
    while px.len() < len {
        let run = match dice.below(3) {
            0 => 1,
            1 => 1 + dice.below(12),
            _ => 1 + dice.below(400),
        };
        let colour = PALETTE[dice.below(PALETTE.len())];
        px.extend(std::iter::repeat_n(colour, run.min(len - px.len())));
    }
    px
}

/// The ends of the runs among `chunk`, found one pair of pixels at a time.
fn ends_by_pairs(chunk: &[Rgb], next: &[Rgb]) -> u64 {
    let mut ends = 0u64;
    for (k, (a, b)) in chunk.iter().zip(next).enumerate() {
        ends |= u64::from(a != b) << k;
    }
    ends
}

/// The runs of `px` as a pack found them: the ends one pair at a time.
fn runs_by_pairs(px: &[Rgb]) -> Vec<Run> {
    let mut cuts = Vec::new();
    for (block, chunk) in px.chunks(BLOCK).enumerate() {
        let base = block * BLOCK;
        let ends = ends_by_pairs(chunk, px.get(base + 1..).unwrap_or_default());
        cuts.extend(
            (0..chunk.len())
                .filter(|k| ends >> k & 1 == 1)
                .map(|k| base + k + 1),
        );
    }
    cuts.push(px.len());
    let mut runs = Vec::new();
    let mut start = 0;
    for end in cuts {
        if end <= start {
            continue;
        }
        let mut left = end - start;
        while left > 0 {
            let len = left.min(LONGEST);
            runs.push(Run {
                len: u8::try_from(len).unwrap(),
                colour: px[start],
            });
            left -= len;
        }
        start = end;
    }
    runs
}

#[test]
fn the_ends_of_runs_are_those_of_a_comparison_of_each_pixel_with_the_next() {
    let mut dice = Lcg(0x9e37_79b9_7f4a_7c15);
    let mut found = 0u32;
    for case in 0..2_000 {
        let len = 1 + dice.below(BLOCK);
        let px = stretches(&mut dice, len + 1);
        let (chunk, next) = (&px[..len], &px[1..]);
        let ends = run_ends(chunk, next);
        assert_eq!(
            ends,
            ends_by_pairs(chunk, next),
            "case {case}, {len} pixels"
        );
        if len < BLOCK {
            assert_eq!(ends >> len, 0, "case {case}: bits beyond the {len} pixels");
        }
        found += ends.count_ones();
    }
    assert!(found > 2_000, "{found} ends found");
}

#[test]
fn pixels_with_none_after_them_have_no_end_and_a_long_chunk_is_cut_at_a_block() {
    let px: Vec<Rgb> = (0..70u8).map(|v| Rgb::new(v, 0, 0)).collect();
    assert_eq!(run_ends(&px[..8], &px[1..8]), 0x7f);
    assert_eq!(run_ends(&px[..3], &[]), 0);
    assert_eq!(run_ends(&px, &px[1..]), u64::MAX);
    assert_eq!(run_ends(&[], &px), 0);
}

#[test]
fn three_hundred_random_canvases_pack_to_the_runs_a_pair_by_pair_pack_makes() {
    let mut dice = Lcg(0x2545_f491_4f6c_dd1d);
    let mut packed = Packed::default();
    let mut runs = 0;
    for case in 0..300 {
        let (w, h) = (1 + dice.below(200), 1 + dice.below(5));
        let mut canvas = Canvas::new(i32::try_from(w).unwrap(), i32::try_from(h).unwrap());
        canvas.px = stretches(&mut dice, w * h);
        packed.pack(&canvas);
        assert_eq!(
            packed.runs,
            runs_by_pairs(&canvas.px),
            "case {case}: {w}x{h}"
        );
        assert_eq!(packed.to_canvas(), canvas, "case {case}: {w}x{h}");
        runs += packed.runs.len();
    }
    assert!(runs > 1_000, "{runs} runs");
}
