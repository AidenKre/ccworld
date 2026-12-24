//! Tests for the token table: its exact lines at the smallest window and a large one, the
//! keys, the scroll, the states with no rows, and the cutting of names.

use ccworld_term::{Cell, Frame, Key, Rgb, Style};

use super::*;
use crate::tokens::range::{Row, Table};
use crate::tokens::{Counts, Label, Tally};
use crate::ui::compose::tone_rgb;
use crate::ui::text::Tone;

pub(super) fn blank(cols: u16, rows: u16) -> Frame {
    let style = Style {
        fg: Rgb::new(1, 2, 3),
        bg: Rgb::new(4, 5, 6),
        bold: false,
    };
    Frame::new(cols, rows, Cell::Glyph { ch: '.', style })
}

/// Row `y` as text, a covered cell leaving out its glyph's second half.
pub(super) fn line(f: &Frame, y: u16) -> String {
    (0..f.cols())
        .filter_map(|c| match f.get(c, y) {
            Some(Cell::Glyph { ch, .. }) => Some(ch),
            _ => None,
        })
        .collect()
}

/// The text of row `y` from `x` for `n` cells.
pub(super) fn cells(f: &Frame, x: u16, y: u16, n: u16) -> String {
    line(f, y)
        .chars()
        .skip(usize::from(x))
        .take(usize::from(n))
        .collect()
}

pub(super) fn fg(f: &Frame, x: u16, y: u16) -> Rgb {
    match f.get(x, y) {
        Some(Cell::Glyph { style, .. }) => style.fg,
        other => panic!("no glyph at ({x},{y}): {other:?}"),
    }
}

pub(super) fn row(id: &str, name: &str, folder: &str, live: bool, counts: [u64; 4]) -> Row {
    Row {
        session: id.to_owned(),
        label: Label {
            name: name.to_owned(),
            folder: folder.to_owned(),
            keeper: false,
        },
        live,
        tally: Tally {
            counts: Counts {
                input: counts[0],
                cache_write: counts[1],
                cache_read: counts[2],
                output: counts[3],
            },
            cold: 0,
            counted: 0,
            subagent_output: 0,
        },
        share_permille: None,
        cold_permille: None,
    }
}

pub(super) fn table(rows: Vec<Row>) -> Table {
    let total = Row {
        session: String::new(),
        label: Label::default(),
        live: false,
        tally: Tally {
            counts: Counts {
                input: 10_000,
                cache_write: 20_000,
                cache_read: 30_000_000,
                output: 400_000,
            },
            ..Tally::default()
        },
        share_permille: Some(1000),
        cold_permille: Some(40),
    };
    Table {
        rows,
        total,
        covers_from_s: Some(1),
        short: false,
    }
}

/// Three sessions: "a" is live and has the most output, "b" has ended and the most input.
pub(super) fn three() -> Table {
    let mut a = row(
        "a",
        "api",
        "web",
        true,
        [9_999, 1_500_000, 2_000_000_000, 412_345],
    );
    a.share_permille = Some(500);
    a.cold_permille = Some(120);
    a.tally.subagent_output = 800;
    let mut b = row("b", "docs", "docs", false, [50_000, 10, 20, 100_000]);
    b.share_permille = Some(250);
    let c = row("c", "", "", true, [5, 600_000, 700, 99_999]);
    table(vec![a, b, c])
}

pub(super) fn view(table: &Table, progress: Progress) -> TokensView<'_> {
    TokensView {
        table,
        progress,
        since: None,
        periods: &[],
        hours: Hours::TwentyFour,
    }
}

pub(super) fn drawn(screen: &mut TokensScreen, t: &Table, cols: u16, rows: u16) -> Frame {
    let mut f = blank(cols, rows);
    screen.draw(&mut f, &view(t, Progress::Ready));
    f
}

pub(super) fn press(screen: &mut TokensScreen, t: &Table, keys: &[Key]) {
    for key in keys {
        screen.key(*key, t);
    }
}

#[test]
fn the_lines_at_the_smallest_window_fill_its_columns_exactly() {
    let t = three();
    let f = drawn(&mut TokensScreen::open(), &t, 136, 40);
    // The box is 132 wide and 36 tall, two cells from each edge.
    assert_eq!(cells(&f, 2, 2, 132), format!("┌{}┐", "─".repeat(130)));
    assert_eq!(cells(&f, 2, 37, 132), format!("└{}┘", "─".repeat(130)));
    assert_eq!(
        f.get(2, 10),
        Some(Cell::Glyph {
            ch: '│',
            style: Style {
                fg: tone_rgb(Tone::Dim),
                bg: Rgb::new(8, 10, 16),
                bold: false
            }
        })
    );
    let title = cells(&f, 4, 3, 128);
    assert_eq!(title.trim_end(), "Token usage · last 5h");
    let header = format!(
        "{:<56}  State  Output  Share   Input  Cache write  Cache read  Cold  Subagents",
        "  Session"
    );
    assert_eq!(cells(&f, 4, 4, 128), header);
    assert_eq!(cells(&f, 4, 5, 128), "─".repeat(128));
    let first = format!(
        "{:<56}  {:<5}  {:>6}  {:>5}  {:>6}  {:>11}  {:>10}  {:>4}  {:>9}",
        "› api · web", "live", "412k", "50%", "9.9k", "1.5M", "2.0G", "12%", "800"
    );
    assert_eq!(cells(&f, 4, 6, 128), first);
    let second = format!(
        "{:<56}  {:<5}  {:>6}  {:>5}  {:>6}  {:>11}  {:>10}  {:>4}  {:>9}",
        "  docs", "ended", "100k", "25%", "50k", "10", "20", "", "0"
    );
    assert_eq!(cells(&f, 4, 7, 128), second);
    // A session with no name or folder is its id.
    assert!(
        cells(&f, 4, 8, 56).starts_with("  c "),
        "{}",
        cells(&f, 4, 8, 56)
    );
    // The rows are 28, then the rule, the total and the keys.
    assert_eq!(cells(&f, 4, 34, 128), "─".repeat(128));
    let total = format!(
        "{:<56}  {:<5}  {:>6}  {:>5}  {:>6}  {:>11}  {:>10}  {:>4}  {:>9}",
        "  Total", "", "400k", "100%", "10k", "20k", "30M", "4%", "0"
    );
    assert_eq!(cells(&f, 4, 35, 128), total);
    assert_eq!(
        cells(&f, 4, 36, 128).trim_end(),
        "[ ] range · j k row · h l sort · Enter go · d detail · u/Esc close"
    );
}

#[test]
fn a_large_window_widens_the_session_column_to_a_limit_and_shows_more_rows() {
    let t = three();
    let f = drawn(&mut TokensScreen::open(), &t, 272, 80);
    // 144 wide and 48 tall, in the middle.
    assert_eq!(cells(&f, 64, 16, 144), format!("┌{}┐", "─".repeat(142)));
    assert_eq!(cells(&f, 64, 63, 144), format!("└{}┘", "─".repeat(142)));
    let header = cells(&f, 66, 18, 140);
    assert_eq!(
        header,
        format!(
            "{:<68}  State  Output  Share   Input  Cache write  Cache read  Cold  Subagents",
            "  Session"
        )
    );
    // 40 rows fit: the rule under them is 40 rows below the first.
    assert_eq!(cells(&f, 66, 20 + 40, 140), "─".repeat(140));
}

#[test]
fn a_frame_too_small_for_the_table_is_left_untouched() {
    let t = three();
    for (cols, rows) in [(91, 40), (136, 14), (50, 10)] {
        let f = drawn(&mut TokensScreen::open(), &t, cols, rows);
        assert_eq!(f, blank(cols, rows), "{cols}x{rows}");
    }
    let least = drawn(&mut TokensScreen::open(), &t, 92, 15);
    assert_ne!(least, blank(92, 15));
}

#[test]
fn the_sorted_column_is_bright_and_the_others_are_plain() {
    let t = three();
    let mut screen = TokensScreen::open();
    let f = drawn(&mut screen, &t, 136, 40);
    let (bright, text, quiet) = (
        tone_rgb(Tone::Bright),
        tone_rgb(Tone::Text),
        tone_rgb(Tone::Quiet),
    );
    // Output is the sorted column: its header and its numbers.
    assert_eq!(fg(&f, 4 + 56 + 2 + 5 + 2 + 5, 4), bright);
    assert_eq!(fg(&f, 4 + 56 + 2 + 5 + 2 + 5, 7), bright);
    // Input is not.
    let input = 4 + 56 + 2 + 5 + 2 + 6 + 2 + 5 + 2 + 5;
    assert_eq!(fg(&f, input, 4), quiet);
    assert_eq!(fg(&f, input, 7), text);
    press(&mut screen, &t, &[Key::Char('l'), Key::Char('l')]);
    let f = drawn(&mut screen, &t, 136, 40);
    assert_eq!(fg(&f, input, 4), bright);
    assert_eq!(fg(&f, input, 7), bright);
    assert_eq!(fg(&f, 4 + 56 + 2 + 5 + 2 + 5, 4), quiet);
}

#[test]
fn h_and_l_move_the_sort_column_and_the_rows_follow_largest_first() {
    let t = three();
    let mut screen = TokensScreen::open();
    let ids = |s: &TokensScreen| -> Vec<String> {
        s.order(&t)
            .iter()
            .map(|&i| t.rows[i].session.clone())
            .collect()
    };
    assert_eq!(
        (screen.sort(), ids(&screen)),
        (Sort::Output, vec!["a".into(), "b".into(), "c".into()])
    );
    press(&mut screen, &t, &[Key::Char('h')]);
    assert_eq!(screen.sort(), Sort::Output, "the first column stays");
    screen.key(Key::Char('l'), &t);
    assert_eq!(screen.sort(), Sort::Share);
    screen.key(Key::Right, &t);
    assert_eq!(
        (screen.sort(), ids(&screen)),
        (Sort::Input, vec!["b".into(), "a".into(), "c".into()])
    );
    screen.key(Key::Char('l'), &t);
    assert_eq!(
        (screen.sort(), ids(&screen)),
        (Sort::CacheWrite, vec!["a".into(), "c".into(), "b".into()])
    );
    screen.key(Key::Char('l'), &t);
    assert_eq!(
        (screen.sort(), ids(&screen)),
        (Sort::CacheRead, vec!["a".into(), "c".into(), "b".into()])
    );
    screen.key(Key::Char('l'), &t);
    // A session with no cold share sorts after those with one.
    assert_eq!(
        (screen.sort(), ids(&screen)),
        (Sort::Cold, vec!["a".into(), "b".into(), "c".into()])
    );
    screen.key(Key::Char('l'), &t);
    assert_eq!(screen.sort(), Sort::Subagents);
    screen.key(Key::Char('l'), &t);
    assert_eq!(screen.sort(), Sort::Subagents, "the last column stays");
    assert_eq!(ids(&screen), ["a", "b", "c"], "ties keep the table's order");
    screen.key(Key::Left, &t);
    assert_eq!(screen.sort(), Sort::Cold);
}

#[test]
fn j_and_k_move_the_chosen_row_and_stop_at_the_ends() {
    let t = three();
    let mut screen = TokensScreen::open();
    let marked = |s: &mut TokensScreen| -> Vec<u16> {
        let f = drawn(s, &t, 136, 40);
        (6..9).filter(|&y| cells(&f, 4, y, 1) == "›").collect()
    };
    assert_eq!(marked(&mut screen), [6]);
    press(&mut screen, &t, &[Key::Char('k')]);
    assert_eq!(marked(&mut screen), [6], "no wrap above");
    press(&mut screen, &t, &[Key::Char('j')]);
    assert_eq!(marked(&mut screen), [7]);
    press(
        &mut screen,
        &t,
        &[Key::Down, Key::Char('j'), Key::Char('j')],
    );
    assert_eq!(marked(&mut screen), [8], "no wrap below");
    press(&mut screen, &t, &[Key::Up]);
    assert_eq!(marked(&mut screen), [7]);
    // The chosen session stays chosen when the order changes under it.
    press(&mut screen, &t, &[Key::Char('l'), Key::Char('l')]);
    assert_eq!(screen.chosen(&t).unwrap().session, "b");
    assert_eq!(marked(&mut screen), [6], "b has the most input");
}

#[test]
fn square_brackets_step_the_range_and_stop_at_its_ends() {
    let t = three();
    let mut screen = TokensScreen::open();
    let title = |s: &mut TokensScreen| {
        cells(&drawn(s, &t, 136, 40), 4, 3, 40)
            .trim_end()
            .to_owned()
    };
    assert_eq!(title(&mut screen), "Token usage · last 5h");
    screen.key(Key::Char(']'), &t);
    assert_eq!(title(&mut screen), "Token usage · last 6h");
    press(&mut screen, &t, &[Key::Char('['), Key::Char('[')]);
    assert_eq!(title(&mut screen), "Token usage · last 4h");
    for _ in 0..40 {
        screen.key(Key::Char('['), &t);
    }
    assert_eq!(title(&mut screen), "Token usage · last 1h");
    for _ in 0..40 {
        screen.key(Key::Char(']'), &t);
    }
    assert_eq!(title(&mut screen), "Token usage · all time");
}

#[test]
fn esc_u_and_q_close_and_unbound_keys_do_nothing() {
    let t = three();
    for key in [Key::Esc, Key::Char('u'), Key::Char('q')] {
        assert_eq!(TokensScreen::open().key(key, &t), TokensAction::Close);
    }
    for key in [Key::Char('x'), Key::Tab, Key::Char('s'), Key::Backspace] {
        let mut screen = TokensScreen::open();
        assert_eq!(screen.key(key, &t), TokensAction::None);
        assert_eq!(
            (screen.range().label(), screen.sort()),
            ("5h", Sort::Output)
        );
    }
}

#[test]
fn enter_goes_to_a_live_session_and_says_why_not_for_an_ended_one() {
    let t = three();
    let mut screen = TokensScreen::open();
    assert_eq!(screen.key(Key::Enter, &t), TokensAction::Go("a".into()));
    screen.key(Key::Char('j'), &t);
    assert_eq!(screen.key(Key::Enter, &t), TokensAction::None);
    let f = drawn(&mut screen, &t, 136, 40);
    assert_eq!(
        cells(&f, 4, 36, 128).trim_end(),
        "docs has ended: there is no window to go to"
    );
    assert_eq!(fg(&f, 4, 36), tone_rgb(Tone::Alert));
    // The next key puts the keys back.
    screen.key(Key::Char('k'), &t);
    let f = drawn(&mut screen, &t, 136, 40);
    assert!(cells(&f, 4, 36, 60).starts_with("[ ] range"));
    screen.say("a reason");
    let f = drawn(&mut screen, &t, 136, 40);
    assert!(cells(&f, 4, 36, 60).starts_with("a reason"));
}

#[test]
fn rows_past_the_last_that_fits_scroll_with_the_chosen_one() {
    let rows: Vec<Row> = (0..40)
        .map(|n| {
            row(
                &format!("s{n:02}"),
                &format!("n{n:02}"),
                "f",
                true,
                [0, 0, 0, 1000 - n],
            )
        })
        .collect();
    let t = table(rows);
    let mut screen = TokensScreen::open();
    let names = |f: &Frame| -> Vec<String> { (6..34).map(|y| cells(f, 6, y, 3)).collect() };
    let f = drawn(&mut screen, &t, 136, 40);
    assert_eq!(names(&f)[0], "n00");
    assert_eq!(names(&f)[27], "n27");
    // Down to the last row that fits: nothing scrolls yet.
    for _ in 0..27 {
        screen.key(Key::Char('j'), &t);
    }
    let f = drawn(&mut screen, &t, 136, 40);
    assert_eq!(names(&f)[0], "n00");
    assert_eq!(cells(&f, 4, 33, 1), "›");
    // One more scrolls by one, keeping the chosen row at the bottom.
    screen.key(Key::Char('j'), &t);
    let f = drawn(&mut screen, &t, 136, 40);
    assert_eq!(
        (names(&f)[0].as_str(), names(&f)[27].as_str()),
        ("n01", "n28")
    );
    assert_eq!(cells(&f, 4, 33, 1), "›");
    // To the end: the last 28 are shown and no further.
    for _ in 0..30 {
        screen.key(Key::Char('j'), &t);
    }
    let f = drawn(&mut screen, &t, 136, 40);
    assert_eq!(
        (names(&f)[0].as_str(), names(&f)[27].as_str()),
        ("n12", "n39")
    );
    assert_eq!(cells(&f, 4, 33, 1), "›");
    // Back up: the window stays until the chosen row would leave it.
    for _ in 0..5 {
        screen.key(Key::Char('k'), &t);
    }
    let f = drawn(&mut screen, &t, 136, 40);
    assert_eq!(names(&f)[0], "n12");
    assert_eq!(cells(&f, 4, 28, 1), "›");
    for _ in 0..30 {
        screen.key(Key::Char('k'), &t);
    }
    // The chosen row, the fifth, is above the window: it moves up to put it at the top.
    let f = drawn(&mut screen, &t, 136, 40);
    assert_eq!(names(&f)[0], "n04");
    assert_eq!(cells(&f, 4, 6, 1), "›");
}

#[test]
fn the_first_row_shown_stays_marked_when_the_order_changes() {
    let mut t = three();
    let mut screen = TokensScreen::open();
    let mut f = blank(136, 40);
    screen.draw(&mut f, &view(&t, Progress::Ready));
    let other = t.rows.iter_mut().find(|r| r.session == "b").unwrap();
    other.tally.counts.output = 9_000_000;
    assert_eq!(screen.key(Key::Enter, &t), TokensAction::Go("a".into()));
}
