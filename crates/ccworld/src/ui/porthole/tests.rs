use ccworld_term::pane::parse_screen;

use super::*;

const COLS: u16 = 136;
const ROWS: u16 = 40;
/// The box a 136 x 40 window gets: left column, top row, columns, rows.
const AREA: (u16, u16, u16, u16) = (4, 3, 128, 34);
/// Its rows of screen.
const SHOWN: usize = 31;

fn under() -> Frame {
    let style = Style {
        fg: BG,
        bg: BG,
        bold: false,
    };
    Frame::new(COLS, ROWS, Cell::Glyph { ch: '.', style })
}

fn view<'a>(screen: Option<&'a ScreenText>, keys: Keys<'a>) -> PortholeView<'a> {
    PortholeView {
        name: "api",
        state: "permission 2m",
        screen,
        up: 0,
        moved: false,
        no_more: false,
        problem: None,
        keys,
    }
}

fn drawn(view: &PortholeView) -> Frame {
    let mut frame = under();
    assert_eq!(draw(&mut frame, view), Some(AREA));
    frame
}

fn row(frame: &Frame, row: u16) -> String {
    (0..frame.cols())
        .filter_map(|col| match frame.get(col, row) {
            Some(Cell::Glyph { ch, .. }) => Some(ch),
            _ => None,
        })
        .collect()
}

/// The text of the box's row `n` of the screen, without the border and padding.
fn line(frame: &Frame, n: u16) -> String {
    let all = row(frame, AREA.1 + 1 + n);
    let inner: String = all.chars().skip(6).take(124).collect();
    inner.trim_end().to_owned()
}

fn keys_line(frame: &Frame) -> String {
    row(frame, AREA.1 + AREA.3 - 2)
}

fn style_at(frame: &Frame, col: u16, line: u16) -> Style {
    match frame.get(AREA.0 + INSET + col, AREA.1 + 1 + line) {
        Some(Cell::Glyph { style, .. }) => style,
        other => panic!("{other:?}"),
    }
}

/// A screen of rows `line 1` to `line n`.
fn numbered_rows(n: usize) -> ScreenText {
    let rows: Vec<String> = (1..=n)
        .map(|at| ["line ", &at.to_string()].concat())
        .collect();
    parse_screen(&rows.join("\r\n"), 1)
}

#[test]
fn a_screen_that_fits_is_shown_whole_under_the_name_and_state() {
    let screen = parse_screen("Do you want to run it?\r\n> 1. Yes\r\n\r\n\r\n", 1);
    let frame = drawn(&view(Some(&screen), Keys::Look));
    assert!(row(&frame, AREA.1).contains("┌─ api · permission 2m ─"));
    assert_eq!(line(&frame, 0), "Do you want to run it?");
    assert_eq!(line(&frame, 1), "> 1. Yes");
    assert_eq!(line(&frame, 2), "");
    assert!(keys_line(&frame).contains("i type here · p/Esc close"));
    assert!(!keys_line(&frame).contains("cut"));
    // The harbour is left around the box.
    assert_eq!(row(&frame, 0), ".".repeat(usize::from(COLS)));
}

#[test]
fn a_taller_screen_keeps_its_bottom_and_says_what_is_cut() {
    let screen = numbered_rows(SHOWN + 5);
    let frame = drawn(&view(Some(&screen), Keys::Look));
    assert_eq!(line(&frame, 0), "line 6");
    assert_eq!(line(&frame, 30), "line 36");
    assert!(keys_line(&frame).contains("close · cut: 5 rows above "));
}

#[test]
fn blank_rows_at_the_bottom_are_not_the_bottom_but_the_cursors_row_is() {
    let blanks = "\r\n".repeat(50);
    let screen = parse_screen(&format!("top\r\n{blanks}"), 1);
    assert_eq!(used_rows(&screen), 1);
    let at = format!("top\r\n{blanks}\x1b[?25h\x1b[40;1H");
    let screen = parse_screen(&at, 1);
    assert_eq!(used_rows(&screen), 40);
    // A coloured or reversed blank is something to see.
    for painted in ["\x1b[44m \r\n", "\x1b[7m \r\n"] {
        let screen = parse_screen(&format!("top\r\n{painted}"), 1);
        assert_eq!(used_rows(&screen), 2, "{painted:?}");
    }
}

#[test]
fn a_wider_screen_is_cut_on_the_right_and_says_so() {
    let long = format!("{}END\r\n", "a".repeat(130));
    let screen = parse_screen(&long, 1);
    let frame = drawn(&view(Some(&screen), Keys::Look));
    assert_eq!(line(&frame, 0), "a".repeat(124));
    assert!(keys_line(&frame).contains(" · cut: the right side"));
    let right = row(&frame, AREA.1 + 1);
    assert!(right.ends_with("a │...."), "{right}");

    let both = [long.clone(), "x\r\n".repeat(SHOWN)].concat();
    let screen = parse_screen(&both, 1);
    let frame = drawn(&view(Some(&screen), Keys::Look));
    assert!(
        !keys_line(&frame).contains("right"),
        "the long row is above"
    );
    let both = ["x\r\n".repeat(SHOWN), long].concat();
    let screen = parse_screen(&both, 1);
    let frame = drawn(&view(Some(&screen), Keys::Look));
    assert!(keys_line(&frame).contains("cut: 1 rows above and the right side"));
    // Trailing spaces past the edge are not a cut.
    let spaces = format!("x{}\r\n", " ".repeat(200));
    let screen = parse_screen(&spaces, 1);
    assert!(!keys_line(&drawn(&view(Some(&screen), Keys::Look))).contains("cut"));
}

#[test]
fn a_wide_character_at_the_edge_is_never_halved() {
    // 123 cells, then a two-cell character that would take cells 124 and 125.
    let screen = parse_screen(&format!("{}港\r\n", "a".repeat(123)), 1);
    let frame = drawn(&view(Some(&screen), Keys::Look));
    assert_eq!(line(&frame, 0), "a".repeat(123));
    let screen = parse_screen("港x\r\n", 1);
    let frame = drawn(&view(Some(&screen), Keys::Look));
    assert_eq!(
        frame.get(AREA.0 + INSET + 1, AREA.1 + 1),
        Some(Cell::Covered)
    );
    assert_eq!(line(&frame, 0), "港x");
}

#[test]
fn colours_attributes_and_the_cursor_are_drawn() {
    let screen = parse_screen(
        "\x1b[31;44ma\x1b[m\x1b[38:2:200:100:0mb\x1b[m\x1b[7mc\x1b[m\x1b[1md\x1b[m\
         \x1b[2me\x1b[m\x1b[38:5:196mf\x1b[38:5:244mg\x1b[38:5:3mh\x1b[m\r\n\
         \x1b[?25h\x1b[1;10H",
        1,
    );
    let frame = drawn(&view(Some(&screen), Keys::Look));
    let at = |col| style_at(&frame, col, 0);
    let text = tone_rgb(Tone::Text);
    assert_eq!((at(0).fg, at(0).bg), (NAMED[1], NAMED[4]));
    assert_eq!((at(1).fg, at(1).bg), (Rgb::new(200, 100, 0), BG));
    assert_eq!((at(2).fg, at(2).bg), (BG, text));
    assert!(at(3).bold && !at(2).bold);
    assert_eq!(at(4).fg, Rgb::new(111, 116, 124));
    assert_eq!(at(5).fg, Rgb::new(255, 0, 0));
    assert_eq!(at(6).fg, Rgb::new(128, 128, 128));
    assert_eq!(at(7).fg, NAMED[3]);
    // The cursor stands past the end of the row, on a cell of its own.
    assert_eq!((at(9).fg, at(9).bg), (BG, text));
    assert_eq!(at(8).bg, BG);
}

#[test]
fn typing_changes_the_frame_and_says_where_the_keys_go() {
    let screen = numbered_rows(1);
    let frame = drawn(&view(Some(&screen), Keys::Type));
    let top = row(&frame, AREA.1);
    assert!(top.contains("╔═ TYPING INTO api · Ctrl-] stops ═"), "{top}");
    assert!(row(&frame, AREA.1 + AREA.3 - 1).contains('╚'));
    assert!(row(&frame, AREA.1 + 1).contains('║'));
    assert!(
        keys_line(&frame)
            .contains("goes to this session, Esc, q and Ctrl-C too · Ctrl-] stops typing")
    );
}

#[test]
fn typing_that_stopped_says_why_and_what_to_press() {
    let why = "the window is gone";
    let frame = drawn(&view(None, Keys::Stopped(why)));
    assert!(keys_line(&frame).contains("typing stopped: the window is gone · Esc to go on"));
    assert!(!row(&frame, AREA.1).contains("TYPING"));
}

#[test]
fn without_a_screen_it_says_why_or_that_it_is_reading() {
    let frame = drawn(&view(None, Keys::Look));
    assert_eq!(line(&frame, 0), "reading the window…");
    assert!(keys_line(&frame).contains(" p/Esc close"));
    assert!(!keys_line(&frame).contains("i type"));
    let mut said = view(None, Keys::Look);
    (said.problem, said.state) = (Some("kitty remote control is off"), "");
    let frame = drawn(&said);
    assert!(row(&frame, AREA.1 + AREA.3 / 2).contains("kitty remote control is off"));
    assert!(row(&frame, AREA.1).contains("┌─ api ─"));
    assert!(!row(&frame, AREA.1 + 1).contains("reading"));
}

#[test]
fn a_name_with_control_characters_is_cleaned_and_a_small_frame_gets_nothing() {
    let mut said = view(None, Keys::Type);
    said.name = "a\x1b]0;x\x07b";
    assert!(row(&drawn(&said), AREA.1).contains("TYPING INTO a]0;xb ·"));
    let style = Style {
        fg: BG,
        bg: BG,
        bold: false,
    };
    let blank = Cell::Glyph { ch: ' ', style };
    assert_eq!(draw(&mut Frame::new(95, 22, blank), &said), None);
    assert_eq!(draw(&mut Frame::new(96, 21, blank), &said), None);
    let least = draw(&mut Frame::new(96, 22, blank), &said);
    assert_eq!(least, Some((4, 3, 88, 16)));
}

#[test]
fn a_view_moved_up_shows_the_rows_above_and_says_what_is_cut_below() {
    let screen = numbered_rows(SHOWN + 5);
    let mut said = view(Some(&screen), Keys::Look);
    (said.up, said.moved) = (3, true);
    let frame = drawn(&said);
    assert_eq!(line(&frame, 0), "line 3");
    assert_eq!(line(&frame, 30), "line 33");
    assert!(keys_line(&frame).contains("· G end · p/Esc close · cut: 2 rows above, 3 below "));
    // Past the top it stops at the top.
    said.up = 50;
    let frame = drawn(&said);
    assert_eq!(line(&frame, 0), "line 1");
    assert!(keys_line(&frame).contains("close · cut: 5 rows below "));
}

#[test]
fn the_key_line_names_scrolling_only_where_there_is_somewhere_to_go() {
    let mut screen = numbered_rows(1);
    assert!(keys_line(&drawn(&view(Some(&screen), Keys::Look))).contains("here · p/Esc"));
    screen.scrolls = true;
    let frame = drawn(&view(Some(&screen), Keys::Look));
    assert!(keys_line(&frame).contains("i type here · ↑↓ scroll · p/Esc close"));
    let mut said = view(Some(&screen), Keys::Look);
    said.no_more = true;
    assert!(keys_line(&drawn(&said)).contains("here · no more to show · p/Esc"));
}

#[test]
fn a_boxs_rows_follow_the_frame_and_what_is_hidden_follows_the_screen() {
    assert_eq!(rows_shown(ROWS), SHOWN);
    assert_eq!(rows_shown(200), 57);
    assert_eq!(rows_shown(4), 0);
    assert_eq!(hidden_rows(&numbered_rows(SHOWN + 5), SHOWN), 5);
    assert_eq!(hidden_rows(&numbered_rows(3), SHOWN), 0);
}

/// What kitty 0.51.1 writes for an image of 4 by 2 cells with the id 42.
const KITTY_IMAGE: &str = concat!(
    "\x1b[m\x1b[38:5:42m\u{10eeee}\u{305}\u{305}\u{10eeee}\u{305}\u{30d}\u{10eeee}\u{10eeee}\r\n",
    "\x1b[m\x1b[38:5:42m\u{10eeee}\u{30d}\u{305}\u{10eeee}\u{30d}\u{30d}\u{10eeee}\u{10eeee}\r\n",
);

#[test]
fn an_image_is_a_frame_of_its_size_and_never_question_marks() {
    let screen = parse_screen(KITTY_IMAGE, 1);
    let frame = drawn(&view(Some(&screen), Keys::Look));
    assert_eq!(
        [line(&frame, 0), line(&frame, 1), line(&frame, 2)],
        ["┌──┐", "└──┘", ""]
    );
}

/// The marks for 0 to 40.
const MARKS: &str = "\u{305}\u{30d}\u{30e}\u{310}\u{312}\u{33d}\u{33e}\u{33f}\u{346}\u{34a}\
    \u{34b}\u{34c}\u{350}\u{351}\u{352}\u{357}\u{35b}\u{363}\u{364}\u{365}\u{366}\u{367}\u{368}\
    \u{369}\u{36a}\u{36b}\u{36c}\u{36d}\u{36e}\u{36f}\u{483}\u{484}\u{485}\u{486}\u{487}\u{592}\
    \u{593}\u{594}\u{595}\u{597}\u{598}";

/// Row `row` of an image with the id `id`, `cols` columns of it from column `from` on.
fn image_row(id: u8, row: usize, from: usize, cols: usize) -> String {
    let mark = |n: usize| MARKS.chars().nth(n).unwrap();
    let cells: String = (1..cols).map(|_| '\u{10eeee}').collect();
    format!(
        "\x1b[38:5:{id}m\u{10eeee}{}{}{cells}\x1b[39m",
        mark(row),
        mark(from)
    )
}

/// The first `rows` rows of the screen drawn for an image of `cols` by `rows` cells.
fn framed(cols: usize, rows: usize, keys: Keys) -> Vec<String> {
    let text: Vec<String> = (0..rows).map(|row| image_row(1, row, 0, cols)).collect();
    let screen = parse_screen(&text.join("\r\n"), 1);
    let frame = drawn(&view(Some(&screen), keys));
    (0..u16::try_from(rows).unwrap())
        .map(|n| line(&frame, n))
        .collect()
}

#[test]
fn an_images_frame_names_it_and_says_how_to_see_it() {
    assert_eq!(
        framed(33, 5, Keys::Look),
        [
            "┌───────────────────────────────┐",
            "│                               │",
            "│ image · Enter goes to its tab │",
            "│                               │",
            "└───────────────────────────────┘",
        ]
    );
    // While typing Enter is the session's, and after typing stopped it does nothing.
    for keys in [Keys::Type, Keys::Stopped("why")] {
        assert_eq!(
            framed(29, 3, keys),
            [
                "┌───────────────────────────┐",
                "│ image · see it in its tab │",
                "└───────────────────────────┘",
            ]
        );
        assert_eq!(framed(28, 3, keys)[1], format!("│{:^26}│", "image"));
    }
}

#[test]
fn a_frame_too_narrow_for_the_label_says_image_or_nothing() {
    assert_eq!(framed(32, 3, Keys::Look)[1], format!("│{:^30}│", "image"));
    assert_eq!(
        framed(9, 3, Keys::Look),
        ["┌───────┐", "│ image │", "└───────┘"]
    );
    assert_eq!(
        framed(8, 3, Keys::Look),
        ["┌──────┐", "│      │", "└──────┘"]
    );
    assert_eq!(framed(3, 3, Keys::Look), ["┌─┐", "│ │", "└─┘"]);
}

#[test]
fn an_image_one_or_two_rows_high_or_columns_wide_is_a_bar_or_a_small_frame() {
    assert_eq!(framed(11, 1, Keys::Look), ["── image ──"]);
    assert_eq!(framed(8, 1, Keys::Look), ["────────"]);
    assert_eq!(framed(1, 1, Keys::Look), ["─"]);
    assert_eq!(framed(2, 1, Keys::Look), ["──"]);
    assert_eq!(framed(11, 2, Keys::Look), ["┌─ image ─┐", "└─────────┘"]);
    assert_eq!(framed(1, 3, Keys::Look), ["│", "│", "│"]);
    assert_eq!(framed(2, 3, Keys::Look), ["│", "│", "│"]);
}

#[test]
fn two_images_are_two_frames_among_the_text_around_them() {
    let one = |row| image_row(1, row, 0, 3);
    let two = |row| image_row(2, row, 0, 4);
    let text = format!("a {}{} b\r\n  {}{}\r\nc", one(0), two(0), one(1), two(1));
    let screen = parse_screen(&text, 1);
    let frame = drawn(&view(Some(&screen), Keys::Look));
    assert_eq!(line(&frame, 0), "a ┌─┐┌──┐ b");
    assert_eq!(line(&frame, 1), "  └─┘└──┘");
    assert_eq!(line(&frame, 2), "c");
}

#[test]
fn an_image_cut_off_has_no_edge_where_it_goes_on() {
    // The program's own screen starts in the image's third row and second column.
    let text = [image_row(1, 2, 1, 9), image_row(1, 3, 1, 9)].join("\r\n");
    let screen = parse_screen(&text, 1);
    let frame = drawn(&view(Some(&screen), Keys::Look));
    assert_eq!(line(&frame, 0), " image  │");
    assert_eq!(line(&frame, 1), "────────┘");

    // The box's own top: the image's first two rows are above the view.
    let mut text: Vec<String> = (0..5).map(|row| image_row(1, row, 0, 9)).collect();
    text.extend((0..SHOWN - 3).map(|_| "x".to_owned()));
    let screen = parse_screen(&text.join("\r\n"), 1);
    let frame = drawn(&view(Some(&screen), Keys::Look));
    assert_eq!(
        [line(&frame, 0), line(&frame, 1), line(&frame, 2)],
        ["│ image │", "│       │", "└───────┘"]
    );
    assert!(keys_line(&frame).contains("2 rows above"));

    // The box's bottom, when the view is moved up.
    let mut text: Vec<String> = (0..SHOWN - 2).map(|_| "x".to_owned()).collect();
    text.extend((0..5).map(|row| image_row(1, row, 0, 9)));
    let screen = parse_screen(&text.join("\r\n"), 1);
    let mut up = view(Some(&screen), Keys::Look);
    up.up = 3;
    let frame = drawn(&up);
    assert_eq!(
        [line(&frame, 29), line(&frame, 30)],
        ["┌───────┐", "│ image │"]
    );
    assert_eq!(row(&frame, AREA.1 + AREA.3 - 1).matches('─').count(), 126);
}

#[test]
fn an_image_wider_than_the_box_has_no_right_edge_and_stays_inside_it() {
    let text = format!("{}{}", "a".repeat(100), image_row(1, 0, 0, 40));
    let screen = parse_screen(&[text.as_str(), "", ""].join("\r\n"), 1);
    let frame = drawn(&view(Some(&screen), Keys::Look));
    // 24 of its 40 columns are in view, with no corner to close them.
    assert!(line(&frame, 0).starts_with(&["a".repeat(100), "─".to_owned()].concat()));
    assert_eq!(line(&frame, 0).chars().count(), 124);
    assert!(line(&frame, 0).contains("─ image ─"));
    assert!(line(&frame, 0).ends_with('─'));
    assert_eq!(row(&frame, AREA.1 + 1).chars().nth(131), Some('│'));
    assert!(keys_line(&frame).contains("cut: the right side"));
    // Wholly past the box's side, nothing of it is drawn.
    let text = format!("{}{}", "a".repeat(130), image_row(1, 0, 0, 4));
    let screen = parse_screen(&text, 1);
    let frame = drawn(&view(Some(&screen), Keys::Look));
    assert_eq!(line(&frame, 0), "a".repeat(124));
}

#[test]
fn an_images_frame_is_quiet_and_shows_the_cursor_and_no_click_moves() {
    let text = format!("{}\x1b[?25h\x1b[1;2H", image_row(1, 0, 0, 30));
    let screen = parse_screen(&text, 1);
    let frame = drawn(&view(Some(&screen), Keys::Look));
    let quiet = tone_rgb(Tone::Quiet);
    for (col, fg, bg) in [(0, quiet, BG), (1, BG, quiet), (12, quiet, BG)] {
        let style = style_at(&frame, col, 0);
        assert_eq!((style.fg, style.bg), (fg, bg), "column {col}");
    }
    let at = (AREA.0 + INSET + 7, AREA.1 + 1);
    assert_eq!(cell_at((COLS, ROWS), &screen, 0, at), Some((7, 0)));
}

#[test]
fn enter_is_named_in_the_key_line_only_while_looking_and_where_it_fits() {
    let screen = parse_screen("ok\r\n", 1);
    let frame = drawn(&view(Some(&screen), Keys::Look));
    assert!(keys_line(&frame).contains("Enter goes to its tab · i type here · p/Esc close"));
    for keys in [Keys::Type, Keys::Stopped("why")] {
        let frame = drawn(&view(Some(&screen), keys));
        assert!(!keys_line(&frame).contains("Enter"));
    }
    let frame = drawn(&view(None, Keys::Look));
    assert!(!keys_line(&frame).contains("Enter"));
    // The line is as wide as its words with Enter, then one cell less.
    let cut = Cut {
        above: 469,
        below: 0,
        right: true,
    };
    let look = view(Some(&screen), Keys::Look);
    let full = key_line(&look, cut, 500).0;
    assert!(
        full.starts_with("Enter goes to its tab · i type here"),
        "{full}"
    );
    assert_eq!(key_line(&look, cut, width(&full)).0, full);
    let narrow = key_line(&look, cut, width(&full) - 1).0;
    assert_eq!(full, format!("Enter goes to its tab · {narrow}"));
}
