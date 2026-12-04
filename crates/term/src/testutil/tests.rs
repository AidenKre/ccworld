//! Tests for `Screen`: each sequence ccworld writes, the text a person would read, and every
//! way strictness fails a test.

use super::{Screen, width};
use crate::Notification;
use crate::diff::sgr;
use crate::frame::{Rgb, Style};
use crate::notify::notification_bytes;
use crate::tty::{ENTER, LEAVE};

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

fn pen(style: Style) -> String {
    let mut out = Vec::new();
    sgr(style, &mut out);
    String::from_utf8(out).unwrap()
}

fn note(id: &str, title: &str, body: &str) -> Notification {
    let (id, title, body) = (id.to_owned(), title.to_owned(), body.to_owned());
    Notification { id, title, body }
}

/// What `try_play` says about `out` on a fresh 6 x 2 screen.
fn error(out: &str) -> String {
    Screen::new(6, 2).try_play(out.as_bytes()).unwrap_err()
}

#[test]
fn text_lands_at_the_cursor_in_the_pen_and_reads_back_trimmed() {
    let mut s = Screen::new(6, 2);
    s.play(format!("\x1b[1;2H{}ab\x1b[2;6H{}c", pen(A), pen(B)).as_bytes());
    assert_eq!(s.row_text(0), " ab");
    assert_eq!(s.row_text(1), "     c");
    assert_eq!(s.cells()[1], Some(('a', A, 1)));
    assert_eq!(s.cells()[2], Some(('b', A, 2)));
    assert_eq!(s.cells()[11], Some(('c', B, 11)));
    assert_eq!(s.cells()[0], None);
}

#[test]
fn a_move_without_numbers_goes_to_the_top_left() {
    let mut s = Screen::new(4, 2);
    s.play(format!("\x1b[2;3H{}x\x1b[Hy", pen(A)).as_bytes());
    assert_eq!(s.row_text(0), "y");
    assert_eq!(s.row_text(1), "  x");
}

#[test]
fn a_wide_char_takes_two_cells_and_reads_once() {
    let mut s = Screen::new(5, 1);
    s.play(format!("{}雪x", pen(A)).as_bytes());
    assert_eq!(s.row_text(0), "雪x");
    assert_eq!(
        s.cells()[..3],
        [Some(('雪', A, 0)), Some(('雪', A, 0)), Some(('x', A, 2))]
    );
    assert_eq!(s.find("x"), Some((0, 2)));
    assert_eq!(s.find("雪x"), Some((0, 0)));
}

#[test]
fn an_enlarged_char_reads_once_at_its_top_left_and_blank_elsewhere() {
    let mut s = Screen::new(5, 3);
    s.play(format!("\x1b[1;2H{}\x1b]66;s=2;X\x07y", pen(A)).as_bytes());
    assert_eq!(s.row_text(0), " X y");
    assert_eq!(s.row_text(1), "");
    assert_eq!(s.cells()[7], Some(('X', A, 1)));
    assert_eq!(s.find("y"), Some((0, 3)));
}

#[test]
fn writing_into_an_enlarged_char_erases_all_of_it() {
    let mut s = Screen::new(9, 8);
    s.play(format!("\x1b[1;1H{}\x1b]66;s=7;X\x07", pen(A)).as_bytes());
    assert_eq!(s.cells().iter().filter(|c| c.is_some()).count(), 49);
    s.play(b"\x1b[7;7Hy");
    assert_eq!(s.cells().iter().filter(|c| c.is_some()).count(), 1);
    assert_eq!(s.row_text(6), "      y");
}

#[test]
fn find_gives_the_first_match_by_row_then_column() {
    let mut s = Screen::new(8, 3);
    s.play(format!("\x1b[2;4H{}ab ab\x1b[3;1Hab", pen(A)).as_bytes());
    assert_eq!(s.find("ab"), Some((1, 3)));
    assert_eq!(s.find("b a"), Some((1, 4)));
    assert_eq!(s.find("ab a"), Some((1, 3)));
    assert_eq!(s.find("abc"), None);
    assert_eq!(s.find(""), None);
    assert_eq!(s.find("      "), Some((0, 0)));
}

#[test]
fn clear_blanks_every_cell_and_keeps_the_cursor() {
    let mut s = Screen::new(4, 2);
    s.play(format!("{}ab\x1b[2Jc", pen(A)).as_bytes());
    assert_eq!(s.row_text(0), "  c");
    assert_eq!(s.cells().iter().filter(|c| c.is_some()).count(), 1);
}

#[test]
fn a_reset_drops_the_pen() {
    let at = format!("{}a\x1b[0mb", pen(A));
    assert_eq!(error(&at), "text 'b' before any style");
}

#[test]
fn enter_sets_the_alt_screen_and_modes_and_leave_undoes_them() {
    let mut s = Screen::new(6, 2);
    assert!(!s.alt_screen());
    assert!(s.cursor_visible());
    s.play(format!("{}zz", pen(A)).as_bytes());
    s.play(ENTER);
    assert!(s.alt_screen());
    assert!(!s.cursor_visible());
    assert!(s.mode(1004) && s.mode(2048));
    assert!(!s.mode(2026));
    assert_eq!(s.row_text(0), "", "entering the alt screen shows it blank");
    s.play(format!("\x1b[?2026h{}hi", pen(B)).as_bytes());
    assert!(s.mode(2026));
    assert_eq!(s.row_text(0), "hi");
    s.play(LEAVE);
    assert!(!s.alt_screen());
    assert!(s.cursor_visible());
    assert!(!s.mode(1004) && !s.mode(2048) && !s.mode(2026));
    assert_eq!(s.row_text(0), "", "the shell's screen is not modelled");
}

#[test]
fn a_notice_is_recorded_with_its_id_title_and_body_exactly() {
    let mut s = Screen::new(6, 2);
    let first = note("ccw-1", "a: b; c", "permission: Bash = yes");
    let second = note("ccw-2", "", "");
    s.play(&notification_bytes(&first).unwrap());
    s.play(&notification_bytes(&second).unwrap());
    assert_eq!(s.notices(), [first, second]);
    assert_eq!(s.row_text(0), "", "a notice draws nothing");
}

#[test]
fn typed_holds_every_char_written_as_text_in_order() {
    let mut s = Screen::new(6, 2);
    s.play(format!("{}a\x1b]66;s=2;X\x07\x1b[2;1Hé", pen(A)).as_bytes());
    assert_eq!(s.typed(), "aXé");
}

#[test]
fn from_cells_shows_them_with_the_cursor_home_and_no_pen() {
    let cells = vec![Some(('q', B, 0)), None, None, Some(('r', A, 3))];
    let mut s = Screen::from_cells(2, cells.clone());
    assert_eq!(s.cells(), cells);
    assert_eq!(s.row_text(1), " r");
    assert_eq!(
        s.try_play(b"x"),
        Err("text 'x' before any style".to_owned())
    );
    s.play(format!("{}x", pen(A)).as_bytes());
    assert_eq!(s.cells()[0], Some(('x', A, 0)));
}

#[test]
fn width_is_two_for_the_wide_ranges_and_one_elsewhere() {
    for ch in [
        '雪', '\u{1100}', '\u{115F}', '\u{3000}', 'ア', '가', '\u{D7A3}', 'Ａ', '\u{FFE6}',
    ] {
        assert_eq!(width(ch), 2, "{ch:?}");
    }
    for ch in [
        'a',
        ' ',
        '…',
        '·',
        'é',
        '\u{1160}',
        '\u{303F}',
        '\u{FF61}',
        '\u{1CD00}',
    ] {
        assert_eq!(width(ch), 1, "{ch:?}");
    }
}

#[test]
#[should_panic(expected = "unknown CSI")]
fn an_unknown_csi_panics() {
    Screen::new(4, 2).play(b"\x1b[3J");
}

#[test]
#[should_panic(expected = "unknown OSC")]
fn an_unknown_osc_panics() {
    Screen::new(4, 2).play(b"\x1b]0;title\x07");
}

#[test]
#[should_panic(expected = "bare ESC")]
fn a_bare_esc_panics() {
    Screen::new(4, 2).play(b"\x1bc");
}

#[test]
fn every_unknown_or_malformed_sequence_is_an_error() {
    let cases = [
        ("\x1b", "bare ESC at the end"),
        ("\x1b7", "bare ESC before '7'"),
        ("\x1b[", "unterminated CSI"),
        ("\x1b[1;2", "unterminated CSI"),
        ("\x1b[2K", "unknown CSI \"2\" 'K'"),
        ("\x1b[?1h", "unknown CSI \"?1\" 'h'"),
        ("\x1b[?25x", "unknown CSI \"?25\" 'x'"),
        ("\x1b[7;1H", "move outside the screen to row 7 col 1"),
        ("\x1b[1;7H", "move outside the screen to row 1 col 7"),
        ("\x1b[0;1H", "move outside the screen to row 0 col 1"),
        ("\x1b[1;0H", "move outside the screen to row 1 col 0"),
        ("\x1b[1H", "unknown CSI \"1\" 'H'"),
        ("\x1b[22;38;2;1;2;3m", "unknown SGR \"22;38;2;1;2;3\""),
        (
            "\x1b[22;38;5;1;2;3;48;2;4;5;6m",
            "unknown SGR \"22;38;5;1;2;3;48;2;4;5;6\"",
        ),
        (
            "\x1b[22;38;2;1;2;3;48;5;4;5;6m",
            "unknown SGR \"22;38;2;1;2;3;48;5;4;5;6\"",
        ),
        (
            "\x1b[22;37;2;1;2;3;48;2;4;5;6m",
            "unknown SGR \"22;37;2;1;2;3;48;2;4;5;6\"",
        ),
        (
            "\x1b[22;38;2;1;2;3;47;2;4;5;6m",
            "unknown SGR \"22;38;2;1;2;3;47;2;4;5;6\"",
        ),
        (
            "\x1b[3;38;2;1;2;3;48;2;4;5;6m",
            "unknown SGR \"3;38;2;1;2;3;48;2;4;5;6\"",
        ),
        (
            "\x1b[22;38;2;256;2;3;48;2;4;5;6m",
            "unknown SGR \"22;38;2;256;2;3;48;2;4;5;6\"",
        ),
        ("\x1b]66;s=2;X", "unterminated OSC"),
        ("\x1b]8;;x\x07", "unknown OSC \"8;;x\""),
        ("\x1b]66;w=2; \x07", "unknown OSC 66 \"w=2\""),
        ("\x1b]66;s=8;X\x07", "unknown OSC 66 \"s=8\""),
        ("\x1b]66;s=0;X\x07", "unknown OSC 66 \"s=0\""),
        ("\x1b]66;s=2\x07", "unknown OSC \"66;s=2\""),
        ("\x1b]66;s=2;XY\x07", "unknown OSC 66 text \"XY\""),
        ("\x1b]66;s=2;\x07", "unknown OSC 66 text \"\""),
    ];
    for (out, want) in cases {
        assert_eq!(error(out), want, "{out:?}");
    }
}

#[test]
fn bad_text_and_notice_chunks_are_errors() {
    let s = pen(A);
    let cases = [
        ("x", "text 'x' before any style"),
        ("\r", "raw control char '\\r'"),
        ("\u{9b}", "raw control char '\\u{9b}'"),
        (
            "\x1b]99;i=a:d=1:p=body;b\x1b\\",
            "notice body without its title: \"i=a:d=1:p=body\"",
        ),
        (
            "\x1b]99;i=a:d=0:p=icon;b\x1b\\",
            "unknown OSC 99 \"i=a:d=0:p=icon\"",
        ),
        (
            "\x1b]99;i=a:d=1:p=title;b\x1b\\",
            "unknown OSC 99 \"i=a:d=1:p=title\"",
        ),
        (
            "\x1b]99;i=a:d=0:p=body;b\x1b\\",
            "unknown OSC 99 \"i=a:d=0:p=body\"",
        ),
        ("\x1b]99;i=a:d=0;b\x1b\\", "unknown OSC 99 \"i=a:d=0\""),
        (
            "\x1b]99;d=0:p=title;b\x1b\\",
            "unknown OSC 99 \"d=0:p=title\"",
        ),
        (
            "\x1b]99;i=a:d:p=title;b\x1b\\",
            "unknown OSC 99 \"i=a:d:p=title\"",
        ),
        (
            "\x1b]99;i=a:d=0:p=title\x1b\\",
            "unknown OSC \"99;i=a:d=0:p=title\"",
        ),
    ];
    for (out, want) in cases {
        assert_eq!(error(out), want, "{out:?}");
    }
    let edge = [
        (format!("\x1b[1;6H{s}雪"), "'雪' split at the edge"),
        (
            format!("\x1b[1;6H{s}ab"),
            "write outside the screen at row 1 col 7",
        ),
        (
            format!("\x1b[1;6H{s}\x1b]66;s=1;X\x07y"),
            "write outside the screen at row 1 col 7",
        ),
    ];
    for (out, want) in edge {
        assert_eq!(error(&out), want, "{out:?}");
    }
    let pending = "\x1b]99;i=a:d=0:p=title;t\x1b\\\x1b]99;i=b:d=1:p=body;b\x1b\\";
    assert_eq!(
        error(pending),
        "notice body without its title: \"i=b:d=1:p=body\""
    );
    let bad = Screen::new(2, 1).try_play(&[0xff]).unwrap_err();
    assert!(bad.starts_with("not UTF-8"), "{bad}");
}

#[test]
fn a_big_char_may_hang_off_the_edge_but_a_wide_one_may_not() {
    let mut s = Screen::new(3, 2);
    s.play(format!("\x1b[1;2H{}\x1b]66;s=3;X\x07", pen(A)).as_bytes());
    assert_eq!(s.cells().iter().filter(|c| c.is_some()).count(), 4);
    assert_eq!(s.cells()[5], Some(('X', A, 1)));
}

#[test]
fn an_error_leaves_what_was_played_before_it() {
    let mut s = Screen::new(4, 1);
    let out = format!("{}ab\x1b[9m", pen(A));
    assert_eq!(
        s.try_play(out.as_bytes()),
        Err("unknown SGR \"9\"".to_owned())
    );
    assert_eq!(s.row_text(0), "ab");
}
