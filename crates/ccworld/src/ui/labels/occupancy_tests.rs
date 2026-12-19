//! Tests that a grid kept between frames lists and clears exactly what a scan of every cell
//! would, whatever was written, reserved, overlapped or resized in between.

use super::*;

/// The old way to list a grid: look at every cell, row by row.
fn scan(g: &TextGrid) -> Vec<(u16, u16, char, Tone)> {
    let mut out = Vec::new();
    for row in 0..g.rows() {
        for col in 0..g.cols() {
            if let Some((ch, tone)) = g.get(col, row) {
                out.push((col, row, ch, tone));
            }
        }
    }
    out
}

/// A small deterministic generator, so a failing layout can be replayed from its seed.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }

    fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[usize::try_from(self.below(of.len() as u64)).unwrap_or(0)]
    }

    fn cell(&mut self, to: u16) -> u16 {
        u16::try_from(self.below(u64::from(to) + 2)).unwrap_or(0)
    }
}

const WORDS: [&str; 8] = [
    "abc",
    "船長",
    "a船b",
    "x…y",
    "  ",
    "Hello world",
    "日本語テキスト",
    "w",
];
const TONES: [Tone; 7] = [
    Tone::Text,
    Tone::Bright,
    Tone::Quiet,
    Tone::Dim,
    Tone::Alert,
    Tone::Danger,
    Tone::Good,
];

fn label(r: &mut Rng) -> Vec<Seg> {
    (0..=r.below(3))
        .map(|_| ((*r.pick(&WORDS)).to_string(), *r.pick(&TONES)))
        .collect()
}

/// Writes a random layout into `g`: loose text, reserved cells, and labels that overlap.
fn build(g: &mut TextGrid, seed: u64) {
    let mut r = Rng(seed | 1);
    let (cols, rows) = (g.cols(), g.rows());
    for _ in 0..r.below(40) {
        let segs = label(&mut r);
        g.put(r.cell(cols), r.cell(rows), &segs);
    }
    for _ in 0..r.below(30) {
        g.reserve(r.cell(cols), r.cell(rows));
    }
    let n = r.below(9);
    let anchors: Vec<LabelAnchor> = (0..n)
        .map(|_| LabelAnchor {
            left: i32::from(r.cell(cols)) * 2 - 6,
            below: i32::from(r.cell(rows)) * 4,
            room: r
                .below(2)
                .eq(&0)
                .then(|| i32::try_from(r.below(60)).unwrap_or(0)),
        })
        .collect();
    let labels: Vec<Vec<Seg>> = (0..n).map(|_| label(&mut r)).collect();
    let top = usize::try_from(r.below(n + 1))
        .ok()
        .filter(|&t| t < labels.len());
    place_labels(g, &anchors, &labels, (2, 4), top);
    for _ in 0..r.below(20) {
        let segs = label(&mut r);
        g.put(r.cell(cols), r.cell(rows), &segs);
    }
}

#[test]
fn a_grid_kept_between_frames_lists_what_a_fresh_one_does_in_row_major_order() {
    let sizes = [
        (136, 40),
        (136, 40),
        (204, 60),
        (65, 2),
        (64, 1),
        (65, 2),
        (9, 4),
        (136, 40),
        (136, 40),
        (7, 3),
    ];
    let mut kept = TextGrid::default();
    let mut listed = 0;
    for (n, &(cols, rows)) in sizes.iter().cycle().take(400).enumerate() {
        let seed = 0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(n as u64 + 1);
        kept.reset(cols, rows);
        build(&mut kept, seed);
        let mut fresh = TextGrid::new(cols, rows);
        build(&mut fresh, seed);
        let want = scan(&fresh);
        assert_eq!(kept.cells(), want, "layout {n} at {cols}x{rows}");
        assert_eq!(kept.iter().collect::<Vec<_>>(), want, "layout {n}");
        assert_eq!(kept, fresh, "layout {n}: a kept grid is a fresh one");
        assert!(
            want.windows(2).all(|w| (w[0].1, w[0].0) < (w[1].1, w[1].0)),
            "layout {n}: rows, then columns, rising"
        );
        listed += usize::from(!want.is_empty());
    }
    assert!(
        listed > 380,
        "only {listed} of 400 layouts have text to list"
    );
}

#[test]
fn resetting_a_grid_of_the_same_size_blanks_only_what_was_written_and_keeps_its_memory() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    g.put(0, 0, &[("船a".to_string(), Tone::Bright)]);
    g.reserve(135, 39);
    g.put(70, 20, &[("x".to_string(), Tone::Dim)]);
    let at = g.cells.as_ptr();
    g.reset(MIN_COLS, MIN_ROWS);
    assert_eq!(g.cells.as_ptr(), at, "the cells are not allocated again");
    assert_eq!(g.cells(), Vec::new());
    assert_eq!(scan(&g), Vec::new());
    assert!(g.cells.iter().all(Option::is_none));
    assert!(g.taken.iter().all(|&w| w == 0));
    assert_eq!(g, TextGrid::new(MIN_COLS, MIN_ROWS));
    g.put(0, 0, &[("z".to_string(), Tone::Text)]);
    assert_eq!(g.cells(), vec![(0, 0, 'z', Tone::Text)]);
}

#[test]
fn resetting_to_another_size_gives_an_empty_grid_of_that_size() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    g.put(3, 3, &[("abc".to_string(), Tone::Text)]);
    g.reset(204, 60);
    assert_eq!((g.cols(), g.rows()), (204, 60));
    assert_eq!(g.cells.len(), 204 * 60);
    assert_eq!(g.taken.len(), (204_usize * 60).div_ceil(64));
    assert_eq!(g.cells(), Vec::new());
    assert_eq!(g, TextGrid::new(204, 60));
    g.reset(10, 5);
    assert_eq!(g.cells.len(), 50);
    assert_eq!(g, TextGrid::new(10, 5));
}

#[test]
fn a_grid_with_no_cells_lists_nothing_and_takes_no_text() {
    let mut g = TextGrid::default();
    assert_eq!(g.cells(), Vec::new());
    assert_eq!(g.put(0, 0, &[("a".to_string(), Tone::Text)]), 0);
    g.reserve(0, 0);
    assert_eq!(g.cells(), Vec::new());
}

#[test]
fn cells_far_apart_in_the_same_and_in_other_words_are_listed_in_order() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    for (col, row) in [
        (135, 39),
        (0, 0),
        (63, 0),
        (64, 0),
        (127, 0),
        (0, 1),
        (2, 1),
    ] {
        g.put(col, row, &[("a".to_string(), Tone::Text)]);
    }
    let spots: Vec<(u16, u16)> = g.iter().map(|c| (c.0, c.1)).collect();
    assert_eq!(
        spots,
        vec![
            (0, 0),
            (63, 0),
            (64, 0),
            (127, 0),
            (0, 1),
            (2, 1),
            (135, 39)
        ]
    );
}
