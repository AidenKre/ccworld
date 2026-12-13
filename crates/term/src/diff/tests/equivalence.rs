//! The diff checked against a model of kitty's screen: over random frame pairs, with and
//! without text sizing, a diff leaves the screen as a full paint of the next frame would, and
//! as the plain reference diff (a full SGR and an absolute move every time) would.

use std::fmt::Write;

use super::legacy::to_write;
use super::screen::{Screen, cells, play};
use super::{A, B, BIG, PLAIN, g, run, sgr_of};
use crate::Caps;
use crate::diff::safe_char;
use crate::frame::{Cell, Frame, Style};

/// Styles that differ from `A` in one attribute each, so a style change can be any subset.
const A_BOLD: Style = Style { bold: true, ..A };
const A_ON_B: Style = Style { bg: B.bg, ..A };
const B_IN_A: Style = Style { fg: A.fg, ..B };
const STYLES: [Style; 5] = [A, B, A_BOLD, A_ON_B, B_IN_A];

/// The diff without delta SGR or relative moves: a full SGR on every style change and an
/// absolute move for every jump, over the same cells as `diff`.
fn reference(prev: Option<&Frame>, next: &Frame, caps: Caps) -> String {
    let mut out = String::from("\x1b[?2026h");
    let same = prev.filter(|p| (p.cols(), p.rows()) == (next.cols(), next.rows()));
    let write = if let Some(prev) = same {
        to_write(prev, next)
    } else {
        out.push_str("\x1b[0m\x1b[2J");
        vec![true; next.cells().len()]
    };
    let (cols, rows) = (usize::from(next.cols()), usize::from(next.rows()));
    let (mut at, mut pen) = (None, None);
    for (i, &cell) in next.cells().iter().enumerate() {
        let (ch, style, scale) = match cell {
            Cell::Glyph { ch, style } if write[i] => (ch, style, None),
            Cell::Scaled { ch, scale, style } if write[i] => (ch, style, Some(scale)),
            _ => continue,
        };
        let (col, row) = (i % cols, i / cols);
        if at != Some((col, row)) {
            write!(out, "\x1b[{};{}H", row + 1, col + 1).unwrap();
        }
        if pen != Some(style) {
            out.push_str(&sgr_of(style));
            pen = Some(style);
        }
        let ch = safe_char(ch);
        let side = usize::from(scale.unwrap_or(1));
        if scale.is_some() && caps.text_scale {
            write!(out, "\x1b]66;s={side};{ch}\x07").unwrap();
            at = Some((col + side, row));
            continue;
        }
        let span = side.min(cols - col);
        write!(out, "{ch}{}", " ".repeat(span - 1)).unwrap();
        at = Some((col + span, row));
        for r in row + 1..(row + side).min(rows) {
            write!(out, "\x1b[{};{}H{}", r + 1, col + 1, " ".repeat(span)).unwrap();
            at = Some((col + span, r));
        }
    }
    out.push_str("\x1b[?2026l");
    out
}

fn painted(f: &Frame, caps: Caps) -> Screen {
    let cols = usize::from(f.cols());
    let mut screen = vec![Some(('?', B, usize::MAX)); f.cells().len()];
    play(&mut screen, cols, &run(None, f, caps).0);
    screen
}

struct Lcg(u64);

impl Lcg {
    fn next(&mut self, n: u8) -> u8 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        u8::try_from((self.0 >> 33) % u64::from(n)).unwrap()
    }
}

/// A small frame of a few narrow glyph kinds, wide `雪` + Covered pairs and non-overlapping
/// blocks, sometimes with a glyph written into a block, the caller's bug the diff still has
/// to survive.
fn random_frame(rng: &mut Lcg, cols: u8) -> Frame {
    let style = |rng: &mut Lcg| STYLES[usize::from(rng.next(5))];
    let narrow =
        |cell: Option<Cell>| matches!(cell, Some(Cell::Glyph { ch, .. }) if cells(ch) == 1);
    let mut f = Frame::new(u16::from(cols), 5, g('.', A));
    let cols = u16::from(cols);
    for r in 0..5 {
        let mut c = 0;
        while c < cols {
            match rng.next(8) {
                0 | 1 => {
                    let ch = char::from(b'a' + rng.next(3));
                    f.set(c, r, g(ch, style(rng)));
                }
                2 if c + 1 < cols => {
                    f.set(c, r, g('雪', style(rng)));
                    c += 1;
                    f.set(c, r, Cell::Covered);
                }
                _ => {}
            }
            c += 1;
        }
    }
    for _ in 0..rng.next(4) {
        let (c, r, s) = (rng.next(6), rng.next(4), 2 + rng.next(2));
        let (c, r) = (u16::from(c) * cols / 7, u16::from(r));
        let free =
            (r..r + u16::from(s)).all(|y| (c..c + u16::from(s)).all(|x| narrow(f.get(x, y))));
        if free {
            f.put_scaled(c, r, char::from(b'P' + s), s, style(rng));
        }
    }
    let (c, r) = (u16::from(rng.next(7)) * cols / 7, u16::from(rng.next(5)));
    let in_block = f.get(c, r) == Some(Cell::Covered)
        && (c == 0 || !matches!(f.get(c - 1, r), Some(Cell::Glyph { ch: '雪', .. })));
    if rng.next(5) == 0 && (narrow(f.get(c, r)) || in_block) {
        f.set(c, r, g('!', B));
    }
    f
}

#[test]
fn a_diff_leaves_the_screen_as_a_full_paint_of_next_would() {
    for caps in [BIG, PLAIN] {
        let mut rng = Lcg(9);
        for round in 0..3000 {
            let prev = random_frame(&mut rng, 7);
            let next = random_frame(&mut rng, 7);
            let mut screen = painted(&prev, caps);
            let (out, n) = run(Some(&prev), &next, caps);
            play(&mut screen, usize::from(next.cols()), &out);
            assert_eq!(
                screen,
                painted(&next, caps),
                "{caps:?} round {round}: {prev:?} -> {next:?}"
            );
            let cells = next.cells().iter().filter(|c| **c != Cell::Covered).count();
            assert!(n <= cells, "round {round}");
            assert_eq!(n == 0, out.is_empty(), "round {round}");
        }
    }
}

/// `prev` with up to three narrow glyphs outside any block changed, so the cells a diff
/// writes sit apart with gaps between them on a row.
fn sparse_change(prev: &Frame, rng: &mut Lcg) -> Frame {
    let mut next = prev.clone();
    for _ in 0..=rng.next(3) {
        let (c, r) = (u16::from(rng.next(23)), u16::from(rng.next(5)));
        if matches!(next.get(c, r), Some(Cell::Glyph { ch, .. }) if cells(ch) == 1) {
            let ch = char::from(b'a' + rng.next(3));
            next.set(c, r, g(ch, STYLES[usize::from(rng.next(5))]));
        }
    }
    next
}

#[test]
fn a_diff_leaves_the_screen_as_the_reference_diff_would() {
    for caps in [BIG, PLAIN] {
        let mut rng = Lcg(17);
        for round in 0..3000 {
            let cols = if round % 2 == 0 { 7 } else { 23 };
            let prev = random_frame(&mut rng, cols);
            let next = if round % 3 == 0 {
                sparse_change(&prev, &mut rng)
            } else {
                random_frame(&mut rng, cols)
            };
            let start = painted(&prev, caps);
            let (mut by_diff, mut by_reference) = (start.clone(), start);
            play(
                &mut by_diff,
                usize::from(cols),
                &run(Some(&prev), &next, caps).0,
            );
            let want = reference(Some(&prev), &next, caps);
            play(&mut by_reference, usize::from(cols), &want);
            assert_eq!(by_diff, by_reference, "{caps:?} round {round}: {want:?}");
        }
    }
}

#[test]
fn a_full_paint_leaves_the_screen_as_the_reference_full_paint_would() {
    for caps in [BIG, PLAIN] {
        let mut rng = Lcg(5);
        for round in 0..500 {
            let next = random_frame(&mut rng, 23);
            let mut by_reference = vec![None; next.cells().len()];
            play(&mut by_reference, 23, &reference(None, &next, caps));
            assert_eq!(painted(&next, caps), by_reference, "{caps:?} round {round}");
        }
    }
}

#[test]
fn the_screen_model_blanks_the_other_half_of_a_wide_char_written_into() {
    let mut screen: Screen = vec![None; 3];
    play(&mut screen, 3, &format!("{}雪x", sgr_of(A)));
    assert_eq!(
        screen,
        [Some(('雪', A, 0)), Some(('雪', A, 0)), Some(('x', A, 2))]
    );
    play(&mut screen, 3, &format!("\x1b[1;2H{}y", sgr_of(B)));
    assert_eq!(screen, [None, Some(('y', B, 1)), Some(('x', A, 2))]);
}

#[test]
fn the_screen_model_erases_a_block_written_into() {
    let mut screen: Screen = vec![None; 6];
    let x = format!("{}\x1b]66;s=2;X\x07", sgr_of(A));
    play(&mut screen, 3, &x);
    assert_eq!(screen.iter().filter(|c| c.is_some()).count(), 4);
    play(&mut screen, 3, &format!("\x1b[2;2H{}y", sgr_of(A)));
    assert_eq!(screen[4], Some(('y', A, 4)));
    assert_eq!(screen.iter().filter(|c| c.is_some()).count(), 1);
}
