//! `diff_damaged` writes the bytes `diff` does, over random writes into a frame a copy follows.

use super::{A, B, BIG, PLAIN, blank, g};
use crate::Caps;
use crate::diff::{diff, diff_damaged};
use crate::frame::{Cell, Frame, Style};

/// Styles that share a colour, so the order of cells matters to the bytes.
const STYLES: [Style; 3] = [A, B, Style { bold: true, ..A }];

/// Plain, octant, covered and wide characters; the wide one is kept outside its word.
const CHARS: [char; 5] = [' ', 'a', '▌', '\u{1CD05}', '雪'];

/// A small generator, so a failing round can be replayed.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).unwrap_or(0) % below
    }
}

/// A frame and the copy a terminal keeps of it, settled with each other.
fn settled(frame: &Frame) -> Frame {
    let mut copy = frame.clone();
    frame.settle(&mut copy);
    copy
}

fn write_some(frame: &mut Frame, rng: &mut Lcg, wide: bool) {
    let (cols, rows) = (usize::from(frame.cols()), usize::from(frame.rows()));
    for _ in 0..rng.next(40) {
        let (col, row) = (rng.next(cols), rng.next(rows));
        let pool = if wide { 5 } else { 4 };
        let cell = match rng.next(pool + 1) {
            4 if !wide => Cell::Covered,
            5 => Cell::Covered,
            n => g(CHARS[n], STYLES[rng.next(STYLES.len())]),
        };
        frame.set(
            u16::try_from(col).unwrap(),
            u16::try_from(row).unwrap(),
            cell,
        );
    }
}

/// The bytes and count of a diff.
type Written = (Vec<u8>, usize);

fn both(shown: &Frame, next: &Frame, caps: Caps) -> (Vec<u8>, usize, Option<Written>) {
    let mut want = Vec::new();
    let cells = diff(Some(shown), next, caps, &mut want);
    let mut got = Vec::new();
    let damaged = diff_damaged(shown, next, caps, &mut got).map(|n| (got, n));
    (want, cells, damaged)
}

#[test]
fn the_bytes_are_the_full_diffs_over_many_frames() {
    for (cols, rows) in [(9, 4), (70, 20), (1, 6), (130, 3)] {
        for caps in [BIG, PLAIN] {
            let mut rng = Lcg(u64::from(cols) * 31 + u64::from(rows));
            let mut next = blank(cols, rows);
            let mut shown = settled(&next);
            let mut by_damage = 0;
            for round in 0..150 {
                write_some(&mut next, &mut rng, false);
                let (want, cells, damaged) = both(&shown, &next, caps);
                assert_eq!(
                    damaged,
                    Some((want.clone(), cells)),
                    "{cols}x{rows} {round}"
                );
                by_damage += usize::from(cells > 0);
                if cells > 0 {
                    assert!(next.copy_damaged_into(&mut shown));
                    next.settle(&mut shown);
                    assert_eq!(shown, next, "{cols}x{rows} round {round}");
                }
            }
            assert!(
                by_damage > 100,
                "{cols}x{rows}: only {by_damage} rounds wrote"
            );
        }
    }
}

#[test]
fn the_bytes_are_the_full_diffs_while_kept_cells_come_and_go() {
    for (cols, rows) in [(9, 4), (70, 20), (130, 3)] {
        for caps in [BIG, PLAIN] {
            let mut rng = Lcg(u64::from(cols) * 17 + u64::from(rows) + 5);
            let mut next = blank(cols, rows);
            let mut shown = settled(&next);
            let (mut kept_rounds, mut written) = (0, 0);
            for round in 0..150 {
                write_some(&mut next, &mut rng, true);
                let (want, cells, damaged) = both(&shown, &next, caps);
                assert_eq!(damaged, Some((want, cells)), "{cols}x{rows} {round}");
                kept_rounds += usize::from(next.has_kept() || shown.has_kept());
                written += usize::from(cells > 0);
                assert!(next.copy_damaged_into(&mut shown));
                next.settle(&mut shown);
                assert_eq!(shown, next, "{cols}x{rows} round {round}");
                assert_eq!(shown.has_kept(), next.has_kept(), "{cols}x{rows} {round}");
            }
            assert!(kept_rounds > 50 && written > 100, "{kept_rounds} {written}");
        }
    }
}

#[test]
fn a_kept_cell_rewritten_to_the_same_char_writes_nothing() {
    let mut next = blank(70, 20);
    next.set(5, 5, g('雪', A));
    next.set(6, 5, Cell::Covered);
    let shown = settled(&next);
    next.set(5, 5, g('雪', A));
    let mut out = b"kept".to_vec();
    assert_eq!(diff_damaged(&shown, &next, BIG, &mut out), Some(0));
    assert_eq!(out, b"kept");
    next.set(5, 5, g('雪', B));
    let (want, cells, damaged) = both(&shown, &next, BIG);
    assert_eq!(damaged, Some((want, cells)));
    assert_eq!(cells, 1);
}

#[test]
fn rounds_that_write_nothing_leave_the_marks_for_the_next_one() {
    let mut next = blank(70, 20);
    let mut shown = settled(&next);
    next.set(3, 3, Cell::Covered);
    next.set(4, 3, g('a', A));
    let mut out = b"kept".to_vec();
    assert_eq!(diff_damaged(&shown, &next, BIG, &mut out), Some(1));
    next.copy_damaged_into(&mut shown);
    next.settle(&mut shown);
    next.set(3, 3, g('b', B));
    let (want, cells, damaged) = both(&shown, &next, BIG);
    assert_eq!(damaged, Some((want, cells)));
    assert_eq!(cells, 1);
}

#[test]
fn marks_that_change_nothing_leave_out_as_it_was() {
    let mut next = blank(70, 20);
    let shown = settled(&next);
    let mut out = b"kept".to_vec();
    assert_eq!(diff_damaged(&shown, &next, BIG, &mut out), Some(0));
    next.set(2, 2, g('x', B));
    next.set(2, 2, g(' ', A));
    assert_eq!(diff_damaged(&shown, &next, BIG, &mut out), Some(0));
    assert_eq!(out, b"kept");
}

#[test]
fn a_write_before_a_covered_cell_is_written_as_the_full_diff_writes_it() {
    let mut next = blank(70, 20);
    let shown = settled(&next);
    next.set(10, 4, g('a', B));
    next.set(11, 4, Cell::Covered);
    next.set(12, 4, g('b', B));
    next.set(2, 5, g('c', A));
    let (want, cells, damaged) = both(&shown, &next, BIG);
    assert_eq!(damaged, Some((want, cells)));
}

#[test]
fn no_bytes_are_written_for_what_cannot_be_read_from_the_marks() {
    let base = blank(70, 20);
    let mut enlarged = base.clone();
    let shown_enlarged = settled(&enlarged);
    enlarged.put_scaled(4, 4, 'x', 2, B);
    let shown = settled(&base);
    let smaller = blank(69, 20);
    let stranger = base.clone();
    for (shown, next) in [
        (&shown_enlarged, &enlarged),
        (&shown, &smaller),
        (&shown, &stranger),
    ] {
        let mut out = b"kept".to_vec();
        assert_eq!(diff_damaged(shown, next, BIG, &mut out), None);
        assert_eq!(out, b"kept");
    }
    let mut over_enlarged = base.clone();
    let mut copy = settled(&over_enlarged);
    copy.put_scaled(0, 0, 'y', 2, B);
    over_enlarged.settle(&mut copy);
    over_enlarged.set(9, 9, g('z', B));
    assert_eq!(
        diff_damaged(&copy, &over_enlarged, BIG, &mut Vec::new()),
        None
    );
}
