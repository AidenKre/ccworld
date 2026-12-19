//! `Backing::mark_differing` compares the pixels with the runs without making the pixels of
//! the picture held first. It must mark the blocks that the comparison of whole rows marks,
//! at widths that cut blocks and segments, with runs that cross blocks and with colours that
//! differ in one bit of one channel.

use ccworld_term::Rgb;

use super::super::Canvas;
use super::super::packed::Run;
use super::super::packed::ends_tests::{Lcg, stretches};
use super::super::track::{BLOCK_H, BLOCK_W, mark};
use super::{Backing, SEGMENT};

/// A repeatable stream of numbers.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(n.max(1)).unwrap()).unwrap()
    }
}

/// The comparison as it was made: each row of the picture held is made whole and compared
/// block by block with the row of `canvas`.
fn mark_differing_reference(held: &Backing, canvas: &Canvas, blocks: &mut [u64]) -> bool {
    if (held.w, held.h) != (canvas.w, canvas.h) {
        return false;
    }
    let w = usize::try_from(held.w).unwrap_or(0);
    let across = w.div_ceil(BLOCK_W);
    let mut whole = vec![Rgb::default(); w];
    for (y, row) in canvas.px.chunks_exact(w.max(1)).enumerate() {
        held.fill(&mut whole, y, 0, w);
        let first = y / BLOCK_H * across;
        let pairs = row.chunks(BLOCK_W).zip(whole.chunks(BLOCK_W));
        for (at, (now, then)) in pairs.enumerate() {
            if now != then {
                mark(blocks, first + at);
            }
        }
    }
    true
}

/// A canvas of runs of one of a few colours, whose lengths run from 1 to 300 pixels.
fn runs_of(dice: &mut Dice, w: i32, h: i32, palette: &[Rgb]) -> Canvas {
    let mut canvas = Canvas::new(w, h);
    let mut at = 0;
    let total = canvas.px.len();
    while at < total {
        let len = match dice.below(4) {
            0 => 1,
            1 => 1 + dice.below(9),
            2 => 1 + dice.below(70),
            _ => 1 + dice.below(300),
        };
        let colour = palette[dice.below(palette.len())];
        for px in canvas.px.iter_mut().skip(at).take(len) {
            *px = colour;
        }
        at += len;
    }
    canvas
}

/// `canvas` with some pixels changed in one bit of one channel, some of them in the first or
/// last pixel of a row or a block.
fn nudged(dice: &mut Dice, canvas: &Canvas, count: usize) -> Canvas {
    let mut out = canvas.clone();
    let (w, h) = (
        usize::try_from(canvas.w).unwrap(),
        usize::try_from(canvas.h).unwrap(),
    );
    for _ in 0..count {
        let (x, y) = match dice.below(3) {
            0 => (dice.below(w), dice.below(h)),
            1 => (w - 1 - dice.below(w.min(2)), dice.below(h)),
            _ => (
                (dice.below(w) / BLOCK_W * BLOCK_W).min(w - 1),
                dice.below(h),
            ),
        };
        let px = &mut out.px[y * w + x];
        let bit = 1u8 << dice.below(8);
        match dice.below(3) {
            0 => px.r ^= bit,
            1 => px.g ^= bit,
            _ => px.b ^= bit,
        }
    }
    out
}

/// A backing holding `canvas`.
fn holding(canvas: &Canvas) -> Backing {
    let mut held = Backing::default();
    held.pack(canvas);
    held
}

/// Both comparisons of `now` with the picture held, which must mark the same blocks.
fn compare(held: &Backing, now: &Canvas, tag: &str) -> usize {
    let words = (usize::try_from(now.w).unwrap().div_ceil(BLOCK_W)
        * usize::try_from(now.h).unwrap().div_ceil(BLOCK_H))
    .div_ceil(64);
    let (mut fast, mut slow) = (vec![0u64; words], vec![0u64; words]);
    assert!(held.mark_differing(now, &mut fast), "{tag}");
    assert!(mark_differing_reference(held, now, &mut slow), "{tag}");
    assert_eq!(fast, slow, "{tag}");
    fast.iter()
        .map(|word| usize::try_from(word.count_ones()).unwrap())
        .sum()
}

#[test]
fn the_blocks_marked_are_those_of_a_comparison_of_whole_rows() {
    let palettes: [&[Rgb]; 3] = [
        &[Rgb::new(10, 20, 30), Rgb::new(10, 20, 31)],
        &[
            Rgb::new(0, 0, 0),
            Rgb::new(255, 255, 255),
            Rgb::new(1, 0, 0),
            Rgb::new(0, 128, 0),
        ],
        &[Rgb::new(7, 7, 7)],
    ];
    let mut dice = Dice(0x2545_f491_4f6c_dd1d);
    let (mut cases, mut marked, mut clean) = (0, 0, 0);
    let widths = (1..=130).chain([64 * 21 + 5, 1360]);
    for w in widths {
        for h in [1, 2, 3, 4, 5, 9] {
            let palette = palettes[cases % palettes.len()];
            let held = runs_of(&mut dice, w, h, palette);
            let backing = holding(&held);
            // The picture itself, and pictures a few bits away from it.
            for count in [0, 1, 2, 5, 40] {
                let now = nudged(&mut dice, &held, count);
                let found = compare(&backing, &now, &format!("{w}x{h} nudged {count}"));
                marked += found;
                clean += usize::from(found == 0);
                cases += 1;
            }
            // Another picture altogether, of the same palette and of another.
            for other in [palette, palettes[(cases + 1) % palettes.len()]] {
                let now = runs_of(&mut dice, w, h, other);
                compare(&backing, &now, &format!("{w}x{h} other"));
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 132 * 6 * 7);
    assert!(marked > 5_000, "{marked} blocks marked");
    assert!(clean > 700, "{clean} comparisons found nothing");
}

#[test]
fn a_difference_in_any_channel_bit_of_any_pixel_of_a_run_marks_its_block_alone() {
    let (w, h) = (21, 5);
    let held = runs_of(&mut Dice(5), w, h, &[Rgb::new(40, 80, 160)]);
    let backing = holding(&held);
    for y in 0..h {
        for x in 0..w {
            for channel in 0..3 {
                for bit in [0u8, 7] {
                    let mut now = held.clone();
                    let px = &mut now.px[usize::try_from(y * w + x).unwrap()];
                    match channel {
                        0 => px.r ^= 1 << bit,
                        1 => px.g ^= 1 << bit,
                        _ => px.b ^= 1 << bit,
                    }
                    let mut blocks = vec![0u64; 1];
                    assert!(backing.mark_differing(&now, &mut blocks));
                    let block = usize::try_from(y / 4 * 3 + x / 8).unwrap();
                    assert_eq!(blocks, vec![1u64 << block], "({x}, {y}) channel {channel}");
                }
            }
        }
    }
}

/// The runs of the segments of `canvas` as a pack found them: the ends one pair of pixels at
/// a time, and the last pixel of a segment always ending a run.
fn segments_by_pairs(canvas: &Canvas) -> (Vec<u32>, Vec<Run>) {
    let (mut starts, mut runs) = (Vec::new(), Vec::new());
    let width = usize::try_from(canvas.w).unwrap();
    for row in canvas.px.chunks_exact(width) {
        for segment in row.chunks(SEGMENT) {
            starts.push(u32::try_from(runs.len()).unwrap());
            let mut start = 0;
            for end in 1..=segment.len() {
                if end == segment.len() || segment[end - 1] != segment[end] {
                    runs.push(Run {
                        len: u8::try_from(end - start).unwrap(),
                        colour: segment[start],
                    });
                    start = end;
                }
            }
        }
    }
    (starts, runs)
}

#[test]
fn three_hundred_random_canvases_are_held_as_the_runs_a_pair_by_pair_pack_makes() {
    let mut dice = Lcg(0x1234_5678_9abc_def1);
    let mut held = Backing::default();
    let mut runs = 0;
    for case in 0..300 {
        let (w, h) = (1 + dice.below(200), 1 + dice.below(5));
        let mut canvas = Canvas::new(i32::try_from(w).unwrap(), i32::try_from(h).unwrap());
        canvas.px = stretches(&mut dice, w * h);
        held.pack(&canvas);
        let (starts, expected) = segments_by_pairs(&canvas);
        assert_eq!(held.starts, starts, "case {case}: {w}x{h}");
        assert_eq!(held.runs, expected, "case {case}: {w}x{h}");
        let mut blocks = vec![0u64; (w.div_ceil(BLOCK_W) * h.div_ceil(BLOCK_H)).div_ceil(64)];
        assert!(held.mark_differing(&canvas, &mut blocks));
        assert!(
            blocks.iter().all(|&word| word == 0),
            "case {case}: the same canvas"
        );
        runs += held.runs.len();
    }
    assert!(runs > 2_500, "{runs} runs");
}
