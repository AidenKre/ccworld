//! The pen's output for small cases: SGRs that name only the attributes that change, relative
//! moves over gaps on a row, and every frame starting with the cursor and style unknown.

use super::{A, B, BIG, PLAIN, blank, g, run, sgr_of};
use crate::frame::{Cell, Rgb, Style};
use crate::testutil::Screen;

#[test]
fn a_style_change_sends_only_the_attributes_that_differ() {
    let fg = Rgb::new(7, 80, 255);
    let cases = [
        (Style { bold: true, ..A }, "\x1b[1m"),
        (Style { fg, ..A }, "\x1b[38;2;7;80;255m"),
        (Style { bg: fg, ..A }, "\x1b[48;2;7;80;255m"),
        (
            Style {
                fg,
                bold: true,
                ..A
            },
            "\x1b[1;38;2;7;80;255m",
        ),
        (
            Style {
                bg: fg,
                bold: true,
                ..A
            },
            "\x1b[1;48;2;7;80;255m",
        ),
        (
            Style { fg, bg: fg, ..A },
            "\x1b[38;2;7;80;255;48;2;7;80;255m",
        ),
        (B, "\x1b[1;38;2;200;100;0;48;2;0;0;255m"),
    ];
    let prev = blank(4, 1);
    for (style, delta) in cases {
        let mut next = prev.clone();
        next.set(1, 0, g('a', A));
        next.set(2, 0, g('b', style));
        let want = format!("\x1b[?2026h\x1b[1;2H{}a{delta}b\x1b[?2026l", sgr_of(A));
        assert_eq!(run(Some(&prev), &next, BIG), (want, 2), "{style:?}");
    }
}

#[test]
fn a_weight_change_back_to_normal_is_22() {
    let prev = blank(3, 1);
    let mut next = prev.clone();
    next.set(0, 0, g('a', Style { bold: true, ..A }));
    next.set(1, 0, g('b', A));
    let (out, _) = run(Some(&prev), &next, BIG);
    assert!(out.contains("a\x1b[22mb"), "{out:?}");
}

#[test]
fn every_frame_starts_with_a_full_sgr_whatever_the_last_one_left() {
    let prev = blank(4, 1);
    let mut first = prev.clone();
    first.set(0, 0, g('a', B));
    let mut second = first.clone();
    second.set(2, 0, g('c', Style { bold: false, ..B }));
    let (out, _) = run(Some(&first), &second, BIG);
    let full = sgr_of(Style { bold: false, ..B });
    assert_eq!(out, format!("\x1b[?2026h\x1b[1;3H{full}c\x1b[?2026l"));
    let mut screen = Screen::new(4, 1);
    // A reset written between frames, as `tty::LEAVE` ends with, drops the terminal's pen.
    let played = run(None, &prev, BIG).0 + &run(Some(&prev), &first, BIG).0 + "\x1b[0m" + &out;
    screen.play(played.as_bytes());
    assert_eq!(
        screen.cells()[2],
        Some(('c', Style { bold: false, ..B }, 2))
    );
    assert_eq!(screen.cells()[0], Some(('a', B, 0)));
}

#[test]
fn a_long_gap_on_a_row_is_one_forward_move_with_every_digit() {
    let prev = blank(40, 2);
    let mut next = prev.clone();
    next.set(3, 1, g('a', B));
    next.set(16, 1, g('b', B));
    next.set(39, 1, g('c', B));
    let want = format!(
        "\x1b[?2026h\x1b[2;4H{}a\x1b[12Cb\x1b[22Cc\x1b[?2026l",
        sgr_of(B)
    );
    assert_eq!(run(Some(&prev), &next, BIG), (want, 3));
}

#[test]
fn after_a_block_a_later_cell_on_its_last_row_moves_forward_and_an_earlier_one_absolutely() {
    let prev = blank(8, 3);
    let mut next = prev.clone();
    next.put_scaled(2, 0, 'X', 2, B);
    next.set(6, 1, g('y', B));
    next.set(0, 2, g('z', B));
    let want = format!(
        "\x1b[?2026h\x1b[1;3H{}X \x1b[2;3H  \x1b[2Cy\x1b[3;1Hz\x1b[?2026l",
        sgr_of(B)
    );
    assert_eq!(run(Some(&prev), &next, PLAIN), (want, 3));
    let mut next = prev.clone();
    next.put_scaled(2, 0, 'X', 2, B);
    next.set(0, 1, g('y', B));
    let want = format!(
        "\x1b[?2026h\x1b[1;3H{}X \x1b[2;3H  \x1b[2;1Hy\x1b[?2026l",
        sgr_of(B)
    );
    assert_eq!(run(Some(&prev), &next, PLAIN), (want, 2));
}

#[test]
fn after_a_wide_glyph_a_gap_is_still_an_absolute_move() {
    let prev = blank(6, 1);
    let mut next = prev.clone();
    next.set(0, 0, g('雪', A));
    next.set(1, 0, Cell::Covered);
    next.set(4, 0, g('x', A));
    let want = format!("\x1b[?2026h\x1b[1;1H{}雪\x1b[1;5Hx\x1b[?2026l", sgr_of(A));
    assert_eq!(run(Some(&prev), &next, BIG), (want, 2));
}
