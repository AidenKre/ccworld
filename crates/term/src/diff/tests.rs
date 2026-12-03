//! Tests for the frame diff: exact bytes for small cases, a model of kitty's screen that checks a
//! diff leaves the screen as a full paint would, and control characters never reaching the
//! terminal.

mod screen;

use super::*;
use crate::frame::Rgb;
use screen::{Screen, play, strip_known};

const A: Style = Style {
    fg: Rgb::new(1, 2, 3),
    bg: Rgb::new(4, 5, 6),
    bold: false,
};
const B: Style = Style {
    fg: Rgb::new(200, 100, 0),
    bg: Rgb::new(0, 0, 255),
    bold: true,
};
const BIG: Caps = Caps { text_scale: true };
const PLAIN: Caps = Caps { text_scale: false };

fn g(ch: char, style: Style) -> Cell {
    Cell::Glyph { ch, style }
}

fn blank(cols: u16, rows: u16) -> Frame {
    Frame::new(cols, rows, g(' ', A))
}

fn run(prev: Option<&Frame>, next: &Frame, caps: Caps) -> (String, usize) {
    let mut out = Vec::new();
    let n = diff(prev, next, caps, &mut out);
    (String::from_utf8(out).unwrap(), n)
}

fn sgr_of(style: Style) -> String {
    let mut out = Vec::new();
    sgr(style, &mut out);
    String::from_utf8(out).unwrap()
}

#[test]
fn sgr_writes_weight_then_both_colours() {
    assert_eq!(sgr_of(A), "\x1b[22;38;2;1;2;3;48;2;4;5;6m");
    assert_eq!(sgr_of(B), "\x1b[1;38;2;200;100;0;48;2;0;0;255m");
}

#[test]
fn sgr_writes_every_digit_of_each_component() {
    let s = Style {
        fg: Rgb::new(10, 99, 255),
        bg: Rgb::new(0, 100, 109),
        bold: false,
    };
    assert_eq!(sgr_of(s), "\x1b[22;38;2;10;99;255;48;2;0;100;109m");
}

#[test]
fn safe_char_replaces_every_kind_of_control_char() {
    for ch in [
        '\0', '\x07', '\x1b', '\x1f', '\x7f', '\u{80}', '\u{9b}', '\u{9d}', '\u{9f}',
    ] {
        assert_eq!(safe_char(ch), '\u{FFFD}', "{ch:?}");
    }
    for ch in [' ', 'a', '~', '\u{a0}', 'é', '雪', '\u{1CD00}'] {
        assert_eq!(safe_char(ch), ch);
    }
}

#[test]
fn identical_frames_write_nothing() {
    let mut f = blank(6, 3);
    f.put_scaled(1, 1, 'x', 2, B);
    let mut out = b"kept".to_vec();
    assert_eq!(diff(Some(&f), &f.clone(), BIG, &mut out), 0);
    assert_eq!(out, b"kept");
}

#[test]
fn one_changed_cell_moves_there_and_writes_it_alone() {
    let prev = blank(8, 4);
    let mut next = prev.clone();
    next.set(5, 2, g('q', B));
    let want = format!("\x1b[?2026h\x1b[3;6H{}q\x1b[?2026l", sgr_of(B));
    assert_eq!(run(Some(&prev), &next, BIG), (want, 1));
}

#[test]
fn output_is_appended_after_what_out_already_holds() {
    let prev = blank(2, 1);
    let mut next = prev.clone();
    next.set(0, 0, g('q', A));
    let mut out = b"kept".to_vec();
    assert_eq!(diff(Some(&prev), &next, BIG, &mut out), 1);
    assert!(out.starts_with(b"kept\x1b[?2026h\x1b[1;1H"));
}

#[test]
fn adjacent_cells_of_one_style_share_one_move_and_one_sgr() {
    let prev = blank(8, 4);
    let mut next = prev.clone();
    next.set(2, 1, g('a', B));
    next.set(3, 1, g('b', B));
    let want = format!("\x1b[?2026h\x1b[2;3H{}ab\x1b[?2026l", sgr_of(B));
    assert_eq!(run(Some(&prev), &next, BIG), (want, 2));
}

#[test]
fn adjacent_cells_of_two_styles_share_one_move_but_not_the_sgr() {
    let prev = blank(8, 4);
    let mut next = prev.clone();
    next.set(2, 1, g('a', B));
    next.set(3, 1, g('b', A));
    let want = format!(
        "\x1b[?2026h\x1b[2;3H{}a{}b\x1b[?2026l",
        sgr_of(B),
        sgr_of(A)
    );
    assert_eq!(run(Some(&prev), &next, BIG), (want, 2));
}

#[test]
fn a_gap_or_a_new_row_needs_a_new_move() {
    let prev = blank(4, 3);
    let mut next = prev.clone();
    next.set(0, 0, g('a', B));
    next.set(2, 0, g('b', B));
    next.set(3, 0, g('c', B));
    next.set(0, 1, g('d', B));
    let want = format!(
        "\x1b[?2026h\x1b[1;1H{}a\x1b[1;3Hbc\x1b[2;1Hd\x1b[?2026l",
        sgr_of(B)
    );
    assert_eq!(run(Some(&prev), &next, BIG), (want, 4));
}

#[test]
fn scaled_cell_is_osc_66_with_text_sizing_and_moves_the_cursor_by_its_scale() {
    let prev = blank(6, 3);
    let mut next = prev.clone();
    next.put_scaled(1, 0, 'X', 2, B);
    next.set(3, 0, g('y', B));
    let (out, n) = run(Some(&prev), &next, BIG);
    let want = format!(
        "\x1b[?2026h\x1b[1;2H{}\x1b]66;s=2;X\x07y\x1b[?2026l",
        sgr_of(B)
    );
    assert_eq!((out, n), (want, 2));
}

#[test]
fn scaled_cell_is_the_plain_char_without_text_sizing() {
    let prev = blank(6, 3);
    let mut next = prev.clone();
    next.put_scaled(1, 0, 'X', 2, B);
    next.set(3, 0, g('y', B));
    let (out, n) = run(Some(&prev), &next, PLAIN);
    let want = format!("\x1b[?2026h\x1b[1;2H{}X\x1b[1;4Hy\x1b[?2026l", sgr_of(B));
    assert_eq!((out, n), (want, 2));
}

#[test]
fn a_scale_of_seven_and_a_wide_frame_write_every_digit() {
    let prev = blank(300, 12);
    let mut next = prev.clone();
    next.put_scaled(120, 10 - 7 + 1, 'Z', 7, A);
    let (out, _) = run(Some(&prev), &next, BIG);
    assert!(out.contains("\x1b[5;121H"), "{out:?}");
    assert!(out.contains("\x1b]66;s=7;Z\x07"), "{out:?}");
}

#[test]
fn replacing_a_scaled_block_by_glyphs_writes_all_four_cells() {
    let mut prev = blank(5, 4);
    prev.put_scaled(1, 1, 'X', 2, B);
    let mut next = prev.clone();
    for (c, r) in [(1, 1), (2, 1), (1, 2), (2, 2)] {
        next.set(c, r, g('.', A));
    }
    let want = format!("\x1b[?2026h\x1b[2;2H{}..\x1b[3;2H..\x1b[?2026l", sgr_of(A));
    assert_eq!(run(Some(&prev), &next, BIG), (want, 4));
}

#[test]
fn a_smaller_block_over_a_larger_one_repaints_the_uncovered_rim() {
    let mut prev = blank(4, 3);
    prev.put_scaled(0, 0, 'X', 3, B);
    let mut next = blank(4, 3);
    next.put_scaled(0, 0, 'Y', 2, B);
    let want = format!(
        "\x1b[?2026h\x1b[1;1H{}\x1b]66;s=2;Y\x07{} \x1b[2;3H \x1b[3;1H   \x1b[?2026l",
        sgr_of(B),
        sgr_of(A)
    );
    assert_eq!(run(Some(&prev), &next, BIG), (want, 6));
}

#[test]
fn changing_a_cell_under_a_kept_scaled_cell_rewrites_the_scaled_cell() {
    let mut prev = blank(5, 4);
    prev.put_scaled(1, 1, 'X', 2, B);
    let mut next = prev.clone();
    next.set(2, 2, g('o', A));
    let want = format!(
        "\x1b[?2026h\x1b[2;2H{}\x1b]66;s=2;X\x07\x1b[3;3H{}o\x1b[?2026l",
        sgr_of(B),
        sgr_of(A)
    );
    assert_eq!(run(Some(&prev), &next, BIG), (want, 2));
}

#[test]
fn a_kept_block_off_the_diagonal_is_found_from_a_cell_under_it() {
    let mut prev = blank(6, 3);
    prev.put_scaled(3, 0, 'X', 2, B);
    let mut next = prev.clone();
    next.set(4, 1, g('o', A));
    let want = format!(
        "\x1b[?2026h\x1b[1;4H{}\x1b]66;s=2;X\x07\x1b[2;5H{}o\x1b[?2026l",
        sgr_of(B),
        sgr_of(A)
    );
    assert_eq!(run(Some(&prev), &next, BIG), (want, 2));
}

#[test]
fn a_block_drawn_over_glyphs_writes_only_its_scaled_cell() {
    let prev = blank(5, 4);
    let mut next = prev.clone();
    next.put_scaled(1, 1, 'X', 2, B);
    let want = format!(
        "\x1b[?2026h\x1b[2;2H{}\x1b]66;s=2;X\x07\x1b[?2026l",
        sgr_of(B)
    );
    assert_eq!(run(Some(&prev), &next, BIG), (want, 1));
}

#[test]
fn a_moved_block_repaints_what_the_old_one_covered() {
    let mut prev = blank(6, 4);
    prev.put_scaled(1, 1, 'X', 2, B);
    let mut next = blank(6, 4);
    next.put_scaled(2, 1, 'X', 2, B);
    let want = format!(
        "\x1b[?2026h\x1b[2;2H{} {}\x1b]66;s=2;X\x07\x1b[3;2H{} \x1b[?2026l",
        sgr_of(A),
        sgr_of(B),
        sgr_of(A)
    );
    assert_eq!(run(Some(&prev), &next, BIG), (want, 3));
}

#[test]
fn a_block_overlapping_a_kept_one_redraws_both() {
    let mut prev = blank(6, 5);
    prev.put_scaled(0, 0, 'P', 2, A);
    let mut next = prev.clone();
    next.put_scaled(1, 1, 'Q', 2, B);
    let (out, n) = run(Some(&prev), &next, BIG);
    let p = out.find("\x1b]66;s=2;P\x07").expect("old block redrawn");
    let q = out.find("\x1b]66;s=2;Q\x07").expect("new block drawn");
    assert!(p < q, "{out:?}");
    assert_eq!(n, 2);
}

#[test]
fn full_paint_without_prev_clears_and_writes_every_cell_but_covered() {
    let mut next = blank(4, 3);
    next.put_scaled(1, 0, 'X', 2, B);
    let (out, n) = run(None, &next, BIG);
    assert_eq!(n, 12 - 3);
    assert!(
        out.starts_with("\x1b[?2026h\x1b[0m\x1b[2J\x1b[1;1H"),
        "{out:?}"
    );
    assert!(out.ends_with("\x1b[?2026l"));
    let want_rows = format!(
        "{} {}\x1b]66;s=2;X\x07{} \x1b[2;1H \x1b[2;4H \x1b[3;1H    ",
        sgr_of(A),
        sgr_of(B),
        sgr_of(A)
    );
    assert!(out.contains(&want_rows), "{out:?}");
}

#[test]
fn full_paint_when_the_size_changed() {
    let prev = blank(4, 3);
    for next in [blank(5, 3), blank(4, 2)] {
        let (out, n) = run(Some(&prev), &next, BIG);
        assert!(out.starts_with("\x1b[?2026h\x1b[0m\x1b[2J"), "{out:?}");
        assert_eq!(n, next.cells().len());
    }
}

#[test]
fn full_paint_of_an_empty_frame_still_clears() {
    let next = blank(0, 0);
    let want = "\x1b[?2026h\x1b[0m\x1b[2J\x1b[?2026l".to_string();
    assert_eq!(run(None, &next, BIG), (want.clone(), 0));
    assert_eq!(run(Some(&blank(1, 1)), &next, BIG), (want, 0));
}

#[test]
fn bold_toggles_on_and_off() {
    let prev = blank(3, 1);
    let mut next = prev.clone();
    next.set(0, 0, g('a', B));
    next.set(1, 0, g('b', A));
    let (out, _) = run(Some(&prev), &next, BIG);
    assert!(out.contains("\x1b[1;38;2;200;100;0;48;2;0;0;255ma\x1b[22;38;2;1;2;3;"));
}

#[test]
fn octants_are_utf8_encoded() {
    let prev = blank(3, 1);
    let mut next = prev.clone();
    next.set(0, 0, g('\u{1CD00}', A));
    let mut out = Vec::new();
    diff(Some(&prev), &next, BIG, &mut out);
    let octant = [0xF0, 0x9C, 0xB4, 0x80];
    assert!(out.windows(4).any(|w| w == octant), "{out:?}");
}

#[test]
fn control_chars_in_glyphs_and_scaled_cells_become_u_fffd() {
    let bad = ['\x1b', '\x07', '\x7f', '\u{9b}', '\u{9d}'];
    let prev = blank(8, 3);
    let mut next = prev.clone();
    for (col, ch) in (0..).zip(bad) {
        next.set(col, 0, g(ch, A));
    }
    next.put_scaled(0, 1, '\x1b', 2, A);
    for caps in [BIG, PLAIN] {
        let (out, n) = run(Some(&prev), &next, caps);
        assert_eq!(n, 6);
        assert_eq!(out.matches('\u{FFFD}').count(), 6, "{out:?}");
        let rest = strip_known(&out);
        assert!(!rest.contains(|c: char| c.is_control()), "{rest:?}");
        assert_eq!(rest, "\u{FFFD}".repeat(6));
    }
}

fn painted(f: &Frame) -> Screen {
    let cols = usize::from(f.cols());
    let mut screen = vec![Some(('?', B, usize::MAX)); f.cells().len()];
    play(&mut screen, cols, &run(None, f, BIG).0);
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

/// A small frame of a few glyph kinds and non-overlapping blocks, sometimes with a glyph
/// written into a block, the caller's bug the diff still has to survive.
fn random_frame(rng: &mut Lcg) -> Frame {
    let style = |rng: &mut Lcg| if rng.next(2) == 0 { A } else { B };
    let mut f = Frame::new(7, 5, g('.', A));
    for r in 0..5 {
        for c in 0..7 {
            if rng.next(4) == 0 {
                let ch = char::from(b'a' + rng.next(3));
                f.set(c, r, g(ch, style(rng)));
            }
        }
    }
    for _ in 0..rng.next(4) {
        let (c, r, s) = (rng.next(6), rng.next(4), 2 + rng.next(2));
        let (c, r) = (u16::from(c), u16::from(r));
        let free = (r..r + u16::from(s)).all(|y| {
            (c..c + u16::from(s)).all(|x| matches!(f.get(x, y), Some(Cell::Glyph { .. })))
        });
        if free {
            f.put_scaled(c, r, char::from(b'P' + s), s, style(rng));
        }
    }
    let (c, r) = (u16::from(rng.next(7)), u16::from(rng.next(5)));
    if rng.next(5) == 0 && !matches!(f.get(c, r), Some(Cell::Scaled { .. })) {
        f.set(c, r, g('!', B));
    }
    f
}

#[test]
fn a_diff_leaves_the_screen_as_a_full_paint_of_next_would() {
    let mut rng = Lcg(9);
    for round in 0..3000 {
        let prev = random_frame(&mut rng);
        let next = random_frame(&mut rng);
        let mut screen = painted(&prev);
        let (out, n) = run(Some(&prev), &next, BIG);
        play(&mut screen, usize::from(next.cols()), &out);
        assert_eq!(
            screen,
            painted(&next),
            "round {round}: {prev:?} -> {next:?}"
        );
        let cells = next.cells().iter().filter(|c| **c != Cell::Covered).count();
        assert!(n <= cells, "round {round}");
        assert_eq!(n == 0, out.is_empty(), "round {round}");
    }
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
