use super::*;
use crate::testutil::width;

mod images;

fn text(row: &[PaneCell]) -> String {
    row.iter().filter_map(|c| c.ch).collect()
}

fn rows(input: &str) -> Vec<String> {
    parse_screen(input, 0)
        .rows
        .iter()
        .map(|r| text(r))
        .collect()
}

fn first_style(input: &str) -> PaneStyle {
    parse_screen(input, 0).rows[0][0].style
}

#[test]
fn a_screen_as_kitty_writes_it_gives_its_rows_and_cursor() {
    // Row 2 wrapped into row 3, so no newline follows its return.
    let input = "one\x1b[m\r\n\r\ntwo\rmore\r\n\x1b[?25h\x1b[4;3H\x1b[1 q";
    let screen = parse_screen(input, 9);
    let got: Vec<String> = screen.rows.iter().map(|r| text(r)).collect();
    assert_eq!(got, ["one", "", "two", "more"]);
    assert_eq!(screen.cursor, Some((2, 3)));
    assert_eq!(screen.window, 9);
}

#[test]
fn a_hidden_cursor_or_none_at_all_is_not_shown() {
    for input in [
        "a\x1b[?25l\x1b[1;1H",
        "a",
        "a\x1b[?25h",
        "a\x1b[?25h\x1b[0;0H",
    ] {
        assert_eq!(parse_screen(input, 0).cursor, None, "{input:?}");
    }
}

#[test]
fn colours_and_attributes_are_read_in_every_form_kitty_writes() {
    let fg = |s: &str| first_style(&format!("\x1b[{s}mx")).fg;
    let bg = |s: &str| first_style(&format!("\x1b[{s}mx")).bg;
    let full = PaneColor::Rgb(Rgb::new(1, 2, 3));
    assert_eq!(fg("31"), PaneColor::Indexed(1));
    assert_eq!(fg("97"), PaneColor::Indexed(15));
    assert_eq!(bg("42"), PaneColor::Indexed(2));
    assert_eq!(bg("101"), PaneColor::Indexed(9));
    for form in ["38:2:1:2:3", "38:2::1:2:3", "38;2;1;2;3"] {
        assert_eq!(fg(form), full, "{form}");
    }
    assert_eq!(bg("48:5:200"), PaneColor::Indexed(200));
    assert_eq!(bg("48;5;200"), PaneColor::Indexed(200));
    assert_eq!(fg("31;39"), PaneColor::Default);
    assert_eq!(bg("41;49"), PaneColor::Default);
    assert_eq!(fg("38:2:999:2:3"), PaneColor::Default);
    // An unknown colour form costs its selector only; what follows is read.
    assert_eq!(fg("38;9;31"), PaneColor::Indexed(1));
    let all = first_style("\x1b[1;2;7mx");
    assert!(all.bold && all.dim && all.reverse);
    let none = first_style("\x1b[1;2;7;22;27mx");
    assert_eq!(none, PaneStyle::default());
    assert_eq!(first_style("\x1b[1;31m\x1b[mx"), PaneStyle::default());
}

#[test]
fn underline_styles_and_underline_colours_set_nothing() {
    // `4:3` is a curly underline, not underline and italic; 58 colours it.
    for input in ["4:3", "58:2:9:9:9", "58;5;4"] {
        let style = first_style(&format!("\x1b[{input}mx"));
        assert_eq!(style, PaneStyle::default(), "{input}");
    }
}

#[test]
fn no_other_sequence_or_control_character_reaches_a_cell() {
    let hostile = concat!(
        "a\x1b[2Jb\x1b[10;10r\x1b]52;c;ZXZpbA==\x07c\x1b]0;title\x1b\\d",
        "\x1bP+q544e\x1b\\e\x1b_Gf=100;AAAA\x1b\\f\x1b(Bg\x1bch\x07i\x08j\x00k\x7fl",
        "\u{9b}31mm\u{202e}n\u{200b}o\x1b[?1049hp\x1b[>4;2mq\x1b]8;;http://x\x1b\\r",
    );
    assert_eq!(rows(hostile), ["abcdefghijkl31mmnopqr"]);
    assert_eq!(first_style("\x1b[>4;2mx"), PaneStyle::default());
}

#[test]
fn a_cut_off_sequence_costs_no_more_than_its_row() {
    for (input, want) in [
        ("a\x1b", vec!["a"]),
        ("a\x1b[", vec!["a"]),
        ("a\x1b[38;2;1", vec!["a"]),
        ("a\x1b]52;c;AAAA", vec!["a"]),
        ("a\x1b]52;c;AAAA\r\nb", vec!["a", "b"]),
        ("a\x1b[31\r\nb", vec!["a", "b"]),
        ("a\x1b[31\x1b[32mb", vec!["ab"]),
        ("\x1b\r\nb", vec!["", "b"]),
    ] {
        assert_eq!(rows(input), want, "{input:?}");
    }
}

#[test]
fn every_prefix_of_a_screen_gives_only_drawable_cells() {
    let input = "\x1b[38:2:1:2:3mA\x1b]8;;u\x1b\\港\u{1f600}\t\x1b[?25h\x1b[2;2H\r\nB\x1b[m\r";
    for (cut, _) in input.char_indices() {
        let (before, after) = input.split_at(cut);
        for part in [before, after] {
            for row in parse_screen(part, 0).rows {
                assert_drawable(&row);
            }
        }
    }
}

/// Every cell holds no control character, and a two-cell character is followed by its half.
fn assert_drawable(row: &[PaneCell]) {
    for (i, cell) in row.iter().enumerate() {
        match cell.ch {
            Some(c) => {
                assert!(!c.is_control(), "{c:?}");
                let halved = row.get(i + 1).is_some_and(|next| next.ch.is_none());
                assert_eq!(width(c) == 2, halved, "{c:?}");
            }
            None => assert!(i > 0 && row[i - 1].ch.is_some()),
        }
    }
}

#[test]
fn every_character_comes_out_at_a_certain_width() {
    for c in (0..=0x0003_FFFF).filter_map(char::from_u32) {
        if matches!(c, '\x1b' | '\r' | '\n') {
            continue;
        }
        let screen = parse_screen(&format!("{c}"), 0);
        for row in &screen.rows {
            assert_drawable(row);
        }
    }
}

#[test]
fn wide_and_uncertain_characters_keep_the_columns_after_them() {
    assert_eq!(
        rows("港|✅|\u{1f600}|\u{10330}|⏺⎿✻❯│"),
        ["港|? |? |?|⏺⎿✻❯│"]
    );
    let screen = parse_screen("港x", 0);
    assert_eq!(screen.rows[0].len(), 3);
    // An emoji selector widens the symbol before it, and only a symbol.
    assert_eq!(rows("⚠\u{fe0f}|a\u{fe0f}|e\u{301}"), ["⚠ |a|e"]);
}

#[test]
fn a_tab_fills_to_the_next_stop() {
    assert_eq!(rows("ab\tc\td"), ["ab      c       d"]);
}

#[test]
fn a_screen_of_any_size_is_cut_to_the_limits() {
    let long = "x".repeat(MAX_COLS + 50);
    assert_eq!(parse_screen(&long, 0).rows[0].len(), MAX_COLS);
    let odd = format!("{}港", "x".repeat(MAX_COLS - 1));
    let row = &parse_screen(&odd, 0).rows[0];
    assert_eq!(row.len(), MAX_COLS);
    assert_drawable(row);
    let numbers: Vec<String> = (0..MAX_ROWS + 3).map(|n| n.to_string()).collect();
    let tall = numbers.join("\r\n") + "\r\n";
    let input = format!("{tall}\x1b[?25h\x1b[{};1H", MAX_ROWS + 3);
    let screen = parse_screen(&input, 0);
    assert_eq!(screen.rows.len(), MAX_ROWS);
    assert_eq!(text(&screen.rows[0]), "3");
    assert_eq!(screen.cursor, Some((0, MAX_ROWS - 1)));
    let above = format!("{tall}\x1b[?25h\x1b[1;1H");
    assert_eq!(parse_screen(&above, 0).cursor, None, "dropped off the top");
}

#[test]
fn a_parameter_list_of_any_length_changes_nothing() {
    let input = format!("\x1b[{}31mx", "1;".repeat(500));
    assert_eq!(first_style(&input), PaneStyle::default());
    assert_eq!(rows(&input), ["x"]);
}

#[test]
fn a_screen_is_never_formatted_with_its_words() {
    let screen = parse_screen("secret words\r", 4);
    assert_eq!(
        format!("{screen:?}"),
        "ScreenText { rows: 1, window: 4, .. }"
    );
}
