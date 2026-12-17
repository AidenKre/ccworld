//! The order of a row's changed cells: the screen is the one column order gives, in fewer bytes
//! where colours repeat along a row, and column order where the order could change the picture.

use super::legacy;
use super::screen::{Screen, play};
use super::{A, B, BIG, g, run, sgr_of};
use crate::diff::{diff, diff_cells};
use crate::frame::{Cell, Frame, Rgb, Style};

const COLS: u16 = 48;
const ROWS: u16 = 24;

/// Four colours a channel pair, so that a cell often shares one with another on its row.
fn style(n: u64) -> Style {
    let c = |i: u64| Rgb::new(u8::try_from(i % 3 * 40).unwrap_or(0), 7, 9);
    Style {
        fg: c(n),
        bg: c(n / 3 + 1),
        bold: false,
    }
}

/// A frame of `COLS` x `ROWS` cells of block, octant and ASCII glyphs in few colours, and
/// `wide` characters where `seed` says, from `seed`.
fn frame(seed: u64, wide: bool) -> Frame {
    let mut f = Frame::new(COLS, ROWS, g(' ', A));
    let mut x = seed.wrapping_mul(2_862_933_555_777_941_757).wrapping_add(3);
    for row in 0..ROWS {
        for col in 0..COLS {
            x = x
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let pick = x >> 33;
            let ch = match pick % 4 {
                0 => '\u{1CD70}',
                1 => '\u{2586}',
                2 => 'x',
                _ => ' ',
            };
            f.set(col, row, g(ch, style(pick >> 4)));
        }
    }
    if wide {
        f.set(5, 3, g('雪', B));
        f.set(6, 3, Cell::Covered);
    }
    f
}

/// `frame(seed)` with every cell that `seed` picks changed.
fn changed(prev: &Frame, seed: u64, share: u64) -> Frame {
    let other = frame(seed, false);
    let mut next = prev.clone();
    for row in 0..ROWS {
        for col in 0..COLS {
            let i = u64::from(row) * u64::from(COLS) + u64::from(col);
            if (i.wrapping_mul(seed | 1) >> 3) % 100 < share {
                next.set(col, row, other.get(col, row).unwrap_or(Cell::Covered));
            }
        }
    }
    next
}

fn shown(prev: &Frame, bytes: &[u8]) -> Screen {
    let mut screen = vec![None; prev.cells().len()];
    play(
        &mut screen,
        usize::from(prev.cols()),
        &run(None, prev, BIG).0,
    );
    play(
        &mut screen,
        usize::from(prev.cols()),
        std::str::from_utf8(bytes).unwrap_or_default(),
    );
    screen
}

#[test]
fn a_big_frame_shows_what_column_order_shows_in_fewer_bytes() {
    let (mut ours, mut theirs) = (0, 0);
    for seed in 1..40 {
        let prev = frame(seed, seed % 5 == 0);
        let next = changed(&prev, seed + 100, 5 + seed * 2);
        let (mut new, mut old) = (Vec::new(), Vec::new());
        let n = diff(Some(&prev), &next, BIG, &mut new);
        assert_eq!(n, legacy::diff(Some(&prev), &next, BIG, &mut old), "{seed}");
        assert_eq!(shown(&prev, &new), shown(&prev, &old), "seed {seed}");
        (ours, theirs) = (ours + new.len(), theirs + old.len());
    }
    assert!(ours * 100 < theirs * 96, "{ours} bytes against {theirs}");
}

#[test]
fn a_row_of_two_colours_alternating_writes_each_colour_once() {
    let mut prev = Frame::new(COLS, ROWS, g('a', A));
    let mut next = prev.clone();
    for col in 0..8 {
        let on = if col % 2 == 0 { A } else { B };
        prev.set(col, 0, g('b', on));
        next.set(col, 0, g('c', if col % 2 == 0 { B } else { A }));
    }
    let (mut new, mut old) = (Vec::new(), Vec::new());
    assert_eq!(diff(Some(&prev), &next, BIG, &mut new), 8);
    legacy::diff(Some(&prev), &next, BIG, &mut old);
    assert_eq!(shown(&prev, &new), shown(&prev, &old));
    let colours = |out: &[u8]| out.windows(5).filter(|w| w == b"38;2;").count();
    assert_eq!((colours(&old), colours(&new)), (8, 2));
}

#[test]
fn diff_cells_orders_a_row_as_the_whole_diff_does() {
    for seed in 1..20 {
        let prev = frame(seed, false);
        let next = changed(&prev, seed + 50, 30);
        let listed: Vec<(u16, u16)> = (0..ROWS)
            .flat_map(|row| (0..COLS).map(move |col| (col, row)))
            .filter(|&(c, r)| prev.get(c, r) != next.get(c, r))
            .collect();
        let (mut whole, mut part) = (Vec::new(), Vec::new());
        let n = diff(Some(&prev), &next, BIG, &mut whole);
        assert_eq!(diff_cells(&prev, &next, &listed, BIG, &mut part), Some(n));
        assert_eq!(part, whole, "seed {seed}");
    }
}

/// The bytes that write row 3 of a diff, from its absolute move to the next row's.
fn third_row(out: &[u8]) -> String {
    let text = String::from_utf8_lossy(out).into_owned();
    let at = text.find("\x1b[3;").unwrap_or(0);
    let to = text.find("\x1b[4;").unwrap_or(text.len());
    text.get(at..to).unwrap_or_default().to_owned()
}

#[test]
fn a_row_the_terminal_may_draw_wider_than_the_frame_is_written_in_column_order() {
    for (ch, covered) in [('雪', true), ('é', false)] {
        let prev = frame(3, false);
        let mut next = changed(&prev, 9, 40);
        next.set(10, 2, g(ch, B));
        if covered {
            next.set(11, 2, Cell::Covered);
        }
        let (mut new, mut old) = (Vec::new(), Vec::new());
        diff(Some(&prev), &next, BIG, &mut new);
        legacy::diff(Some(&prev), &next, BIG, &mut old);
        assert_eq!(third_row(&new), third_row(&old), "{ch}");
        assert!(third_row(&old).contains(ch), "{ch}");
    }
}

#[test]
fn a_small_frame_is_written_in_column_order() {
    let mut prev = Frame::new(12, 4, g('a', A));
    let mut next = prev.clone();
    for col in 0..8 {
        prev.set(col, 1, g('b', if col % 2 == 0 { A } else { B }));
        next.set(col, 1, g('c', if col % 2 == 0 { B } else { A }));
    }
    let (mut new, mut old) = (Vec::new(), Vec::new());
    diff(Some(&prev), &next, BIG, &mut new);
    legacy::diff(Some(&prev), &next, BIG, &mut old);
    assert_eq!(new, old);
}

/// A frame of 'a' in `A` with the glyphs of `cells` ((col, style)) changed to 'c' on row 0.
fn row_of(cells: &[(u16, Style)]) -> (Frame, Frame) {
    let prev = Frame::new(COLS, ROWS, g('a', A));
    let mut next = prev.clone();
    for &(col, style) in cells {
        next.set(col, 0, g('c', style));
    }
    (prev, next)
}

#[test]
fn a_cell_that_changes_no_colour_is_written_before_one_that_changes_two() {
    let (prev, next) = row_of(&[(0, B), (1, A), (2, B)]);
    let mut out = Vec::new();
    assert_eq!(diff(Some(&prev), &next, BIG, &mut out), 3);
    let want = format!(
        "\x1b[?2026h\x1b[1;1H{}c\x1b[1Cc\x1b[1;2H{}c\x1b[?2026l",
        sgr_of(B),
        sgr_of(A)
    );
    assert_eq!(String::from_utf8_lossy(&out), want);
}

#[test]
fn of_two_cells_that_change_as_many_colours_the_nearer_is_written_first() {
    let (prev, next) = row_of(&[(0, B), (1, A), (2, B), (5, A)]);
    let mut out = Vec::new();
    assert_eq!(diff(Some(&prev), &next, BIG, &mut out), 4);
    // After the cells at 0 and 2 the cursor is at 3: column 5 is a short move on, column 1 a
    // jump back.
    let want = format!(
        "\x1b[?2026h\x1b[1;1H{}c\x1b[1Cc\x1b[2C{}c\x1b[1;2Hc\x1b[?2026l",
        sgr_of(B),
        sgr_of(A)
    );
    assert_eq!(String::from_utf8_lossy(&out), want);
}

#[test]
fn the_cells_a_window_cannot_reach_wait_for_their_turn() {
    // Eleven cells in B apart from the first, which is in A: all are written, once.
    let cells: Vec<(u16, Style)> = (0..12)
        .map(|c| (c * 2, if c == 0 { A } else { B }))
        .collect();
    let (prev, next) = row_of(&cells);
    let mut out = Vec::new();
    assert_eq!(diff(Some(&prev), &next, BIG, &mut out), 12);
    let text = String::from_utf8_lossy(&out);
    assert_eq!(text.matches('c').count(), 12);
}

/// `diff` with big frames' rows looking at `window` cells.
fn run_windowed(window: usize, prev: &Frame, next: &Frame) -> Vec<u8> {
    crate::diff::order::TESTING.with(|w| w.set(Some(window)));
    let mut out = Vec::new();
    diff(Some(prev), next, BIG, &mut out);
    crate::diff::order::TESTING.with(|w| w.set(None));
    out
}

#[test]
fn every_window_shows_the_screen_column_order_shows() {
    for seed in 1..30 {
        let prev = frame(seed, seed % 4 == 0);
        let next = changed(&prev, seed + 200, 5 + seed * 3);
        let mut old = Vec::new();
        legacy::diff(Some(&prev), &next, BIG, &mut old);
        for window in [1, 2, 4, 10, 64] {
            let new = run_windowed(window, &prev, &next);
            assert_eq!(shown(&prev, &new), shown(&prev, &old), "{seed} {window}");
        }
    }
}

#[test]
fn a_window_of_one_writes_column_order_and_a_wider_one_writes_fewer_bytes() {
    let (mut bytes, mut old_bytes) = ([0; 3], 0);
    for seed in 1..30 {
        let prev = frame(seed, false);
        let next = changed(&prev, seed + 300, 20);
        let mut old = Vec::new();
        legacy::diff(Some(&prev), &next, BIG, &mut old);
        old_bytes += old.len();
        for (n, window) in [1, 4, 10].into_iter().enumerate() {
            let new = run_windowed(window, &prev, &next);
            if window == 1 {
                assert_eq!(new, old, "{seed}");
            }
            bytes[n] += new.len();
        }
    }
    assert_eq!(bytes[0], old_bytes);
    assert!(bytes[1] < bytes[0] && bytes[2] < bytes[1], "{bytes:?}");
}

#[test]
fn a_window_not_asked_for_is_the_built_in_one() {
    assert_eq!(crate::diff::order::window(), 10);
}
