//! The diff held to the bytes the first writer gave, over seeded random frame pairs: wide and
//! enlarged chars, blocks that overlap or run off the frame, stray covered cells, control
//! characters, resizes and a screen of unknown content.

use super::legacy;
use super::{BIG, PLAIN};
use crate::Caps;
use crate::diff::diff;
use crate::frame::{Cell, Frame, Rgb, Style};

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }

    fn small(&mut self, n: u16) -> u16 {
        u16::try_from(self.below(u64::from(n))).unwrap_or(0)
    }
}

/// Three colours a channel and bold or not: few enough that a changed style often equals the
/// old one in some attributes.
fn style(rng: &mut Rng) -> Style {
    let colour = |rng: &mut Rng| {
        let mut part = || u8::try_from(rng.below(2) * 90).unwrap_or(0);
        Rgb::new(part(), part(), part())
    };
    let (fg, bg, bold) = (colour(rng), colour(rng), rng.below(2) == 0);
    Style { fg, bg, bold }
}

/// Characters of every width, the controls the diff must not pass on, and one past the BMP.
const CHARS: [char; 12] = [
    'a',
    'b',
    ' ',
    '雪',
    '寒',
    '😀',
    '\x1b',
    '\u{9b}',
    '\x7f',
    '\u{1CD00}',
    '\u{1CE00}',
    'é',
];

fn cell(rng: &mut Rng) -> Cell {
    let ch = CHARS[usize::try_from(rng.below(12)).unwrap_or(0)];
    match rng.below(10) {
        0 => Cell::Covered,
        1 => Cell::Scaled {
            ch,
            scale: u8::try_from(1 + rng.below(8)).unwrap_or(1),
            style: style(rng),
        },
        _ => Cell::Glyph {
            ch,
            style: style(rng),
        },
    }
}

/// A frame of up to 12 x 7 cells with scattered cells, then blocks put anywhere, over each
/// other and off the edge, so what `Frame` says is the caller's bug is covered too.
fn frame(rng: &mut Rng, cols: u16, rows: u16) -> Frame {
    let mut f = Frame::new(
        cols,
        rows,
        Cell::Glyph {
            ch: '.',
            style: style(rng),
        },
    );
    for r in 0..rows {
        for c in 0..cols {
            if rng.below(3) == 0 {
                f.set(c, r, cell(rng));
            }
        }
    }
    for _ in 0..rng.below(4) {
        let scale = u8::try_from(rng.below(8)).unwrap_or(0);
        let (c, r, st) = (rng.small(cols), rng.small(rows), style(rng));
        f.put_scaled(c, r, 'W', scale, st);
    }
    f
}

/// `f` with a few cells set again.
fn nudged(f: &Frame, rng: &mut Rng) -> Frame {
    let mut g = f.clone();
    for _ in 0..=rng.below(4) {
        let (c, r) = (rng.small(f.cols()), rng.small(f.rows()));
        let cell = cell(rng);
        g.set(c, r, cell);
    }
    g
}

fn same_bytes(prev: Option<&Frame>, next: &Frame, caps: Caps, what: &str) {
    let (mut new, mut old) = (b"kept".to_vec(), b"kept".to_vec());
    let counts = (
        diff(prev, next, caps, &mut new),
        legacy::diff(prev, next, caps, &mut old),
    );
    assert_eq!(counts.0, counts.1, "{what}: cells for {prev:?} -> {next:?}");
    assert_eq!(
        String::from_utf8_lossy(&new),
        String::from_utf8_lossy(&old),
        "{what}: bytes for {prev:?} -> {next:?}"
    );
}

#[test]
fn the_diff_writes_what_the_first_writer_wrote_for_unrelated_frames() {
    for caps in [BIG, PLAIN] {
        let mut rng = Rng(3);
        for round in 0..4000 {
            let (cols, rows) = (1 + rng.small(12), 1 + rng.small(7));
            let (prev, next) = (frame(&mut rng, cols, rows), frame(&mut rng, cols, rows));
            same_bytes(Some(&prev), &next, caps, &format!("round {round}"));
        }
    }
}

#[test]
fn the_diff_writes_what_the_first_writer_wrote_for_near_frames() {
    for caps in [BIG, PLAIN] {
        let mut rng = Rng(11);
        for round in 0..4000 {
            let (cols, rows) = (1 + rng.small(12), 1 + rng.small(7));
            let prev = frame(&mut rng, cols, rows);
            let next = nudged(&prev, &mut rng);
            same_bytes(Some(&prev), &next, caps, &format!("round {round}"));
            same_bytes(Some(&next), &next, caps, &format!("round {round} same"));
        }
    }
}

#[test]
fn the_diff_writes_what_the_first_writer_wrote_after_a_resize_or_from_nothing() {
    for caps in [BIG, PLAIN] {
        let mut rng = Rng(23);
        for round in 0..1500 {
            let (cols, rows) = (1 + rng.small(12), 1 + rng.small(7));
            let next = frame(&mut rng, cols, rows);
            let (c2, r2) = (1 + rng.small(12), 1 + rng.small(7));
            let other = frame(&mut rng, c2, r2);
            same_bytes(Some(&other), &next, caps, &format!("round {round} resized"));
            same_bytes(None, &next, caps, &format!("round {round} none"));
        }
    }
}

#[test]
fn a_frame_of_no_cells_is_diffed_as_before() {
    for (cols, rows) in [(0, 0), (0, 3), (4, 0)] {
        let f = Frame::new(cols, rows, Cell::Covered);
        same_bytes(Some(&f), &f, BIG, "empty same");
        same_bytes(None, &f, BIG, "empty none");
    }
}
