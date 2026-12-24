//! Tests for the states of the token table with few or no rows, its title, and how a session's
//! name is cut to its column.

use ccworld_term::{Cell, Key};

use super::tests::{blank, cells, drawn, fg, row, table, three, view};
use super::*;
use crate::ui::compose::tone_rgb;
use crate::ui::text::Tone;

#[test]
fn a_table_with_nothing_in_it_says_so_in_the_middle_of_the_rows() {
    let empty = Table {
        covers_from_s: None,
        ..table(Vec::new())
    };
    let mut f = blank(136, 40);
    TokensScreen::open().draw(&mut f, &view(&empty, Progress::NoData));
    let words = "No token usage recorded yet.";
    let middle = cells(&f, 4, 6 + 14, 128);
    assert_eq!(middle.trim(), words);
    assert_eq!(middle.find(words), Some((128 - words.len()) / 2));
    // No total row for nothing.
    assert_eq!(cells(&f, 4, 35, 128).trim(), "");
    // Data, but none in this range.
    let none_here = Table {
        covers_from_s: Some(5),
        ..table(Vec::new())
    };
    let mut f = blank(136, 40);
    TokensScreen::open().draw(&mut f, &view(&none_here, Progress::Ready));
    assert_eq!(cells(&f, 4, 20, 128).trim(), "No usage in this range.");
}

#[test]
fn while_reading_the_title_says_how_far_and_that_the_rows_are_incomplete() {
    let t = three();
    let mut f = blank(136, 40);
    let reading = Progress::Reading {
        done: 120,
        found: 800,
    };
    TokensScreen::open().draw(&mut f, &view(&t, reading));
    assert_eq!(
        cells(&f, 4, 3, 128).trim_end(),
        "Token usage · last 5h · reading 120 of 800 files, incomplete"
    );
    assert_eq!(fg(&f, 4 + 30, 3), tone_rgb(Tone::Alert));
    assert!(
        cells(&f, 4, 6, 20).contains("api"),
        "the rows so far are shown"
    );
    let mut f = blank(136, 40);
    let unknown = Progress::Reading { done: 0, found: 0 };
    TokensScreen::open().draw(&mut f, &view(&t, unknown));
    assert!(cells(&f, 4, 3, 128).contains("reading transcripts, incomplete"));
    // Nothing found yet.
    let empty = Table {
        covers_from_s: None,
        ..table(Vec::new())
    };
    let mut f = blank(136, 40);
    TokensScreen::open().draw(&mut f, &view(&empty, reading));
    assert_eq!(
        cells(&f, 4, 20, 128).trim(),
        "Reading transcripts: no usage found so far."
    );
}

#[test]
fn a_range_longer_than_the_history_says_where_the_data_starts() {
    let t = three();
    let mut f = blank(136, 40);
    let v = TokensView {
        since: Some("3 Nov"),
        ..view(&t, Progress::Ready)
    };
    TokensScreen::open().draw(&mut f, &v);
    assert_eq!(
        cells(&f, 4, 3, 128).trim_end(),
        "Token usage · last 5h · data from 3 Nov"
    );
    let mut f = blank(136, 40);
    let both = TokensView {
        progress: Progress::Reading { done: 1, found: 2 },
        ..v
    };
    TokensScreen::open().draw(&mut f, &both);
    assert_eq!(
        cells(&f, 4, 3, 128).trim_end(),
        "Token usage · last 5h · reading 1 of 2 files, incomplete · data from 3 Nov"
    );
}

#[test]
fn a_title_too_long_for_the_box_is_cut_with_an_ellipsis() {
    let t = three();
    let mut f = blank(92, 15);
    let v = TokensView {
        since: Some("3 Nov"),
        progress: Progress::Reading {
            done: 1_000_000,
            found: 8_000_000,
        },
        ..view(&t, Progress::Ready)
    };
    TokensScreen::open().draw(&mut f, &v);
    let title = cells(&f, 4, 3, 84);
    assert!(title.trim_end().ends_with('…'), "{title:?}");
    assert_eq!(cells(&f, 89, 3, 1), "│", "the box's edge is intact");
}

#[test]
fn a_session_is_named_by_its_name_and_folder_cut_to_the_column() {
    let at = |name: &str, folder: &str, keeper: bool, max: usize| {
        let mut r = row("0123456789abcdef", name, folder, true, [0; 4]);
        r.label.keeper = keeper;
        cols::session_text(&r, max)
    };
    assert_eq!(at("api", "web", false, 54), "api · web");
    assert_eq!(at("web", "web", false, 54), "web", "the same twice is once");
    assert_eq!(at("api", "", false, 54), "api");
    assert_eq!(at("", "web", false, 54), "web");
    assert_eq!(at("", "", false, 54), "01234567");
    assert_eq!(at("", "", true, 54), "keeper");
    assert_eq!(at("abcdefghij", "klm", false, 8), "abcdefg…");
    assert_eq!(at("日本語日本語", "x", false, 7), "日本語…");
    assert_eq!(at("a\tb\nc", "", false, 54), "a b c");
}

#[test]
fn a_wide_name_in_a_row_leaves_the_columns_where_they_are() {
    let t = table(vec![row(
        "w",
        "日本語日本語日本語日本語日本語日本語日本語日本語日本語日本語日本語日本語日本語日本語",
        "フォルダ",
        true,
        [1, 2, 3, 4],
    )]);
    let f = drawn(&mut TokensScreen::open(), &t, 136, 40);
    // "live" is where the State column starts, however wide the name was.
    assert!(matches!(f.get(62, 6), Some(Cell::Glyph { ch: 'l', .. })));
    assert!(matches!(f.get(62, 4), Some(Cell::Glyph { ch: 'S', .. })));
    assert_eq!(
        (0..136)
            .filter(|&c| f.get(c, 6) == Some(Cell::Covered))
            .count(),
        26,
        "26 wide characters of the name and an ellipsis"
    );
}

/// Draws `screen`, then says where Enter goes, both sessions of `table` being live.
fn marked(screen: &mut TokensScreen, table: &Table) -> TokensAction {
    screen.draw(&mut blank(136, 40), &view(table, Progress::Ready));
    screen.key(Key::Enter, table)
}

/// [`three`] with "b" live too; "b" has the most input, "a" the most output.
fn both_live() -> Table {
    let mut t = three();
    for row in &mut t.rows {
        row.live = true;
    }
    t
}

fn go(id: &str) -> TokensAction {
    TokensAction::Go(id.to_owned())
}

#[test]
fn rows_shown_while_the_history_is_read_are_not_held() {
    let mut t = both_live();
    let mut screen = TokensScreen::open();
    let reading = Progress::Reading { done: 1, found: 2 };
    screen.draw(&mut blank(136, 40), &view(&t, reading));
    t.rows
        .push(row("z", "late", "web", true, [1, 1, 1, 9_000_000]));
    assert_eq!(marked(&mut screen, &t), go("z"));
}

#[test]
fn a_new_sort_or_range_marks_its_top_row_unless_one_was_chosen() {
    let t = both_live();
    let to_input = [Key::Char('l'), Key::Char('l')];
    let mut screen = TokensScreen::open();
    assert_eq!(marked(&mut screen, &t), go("a"));
    for k in to_input {
        screen.key(k, &t);
    }
    assert_eq!(marked(&mut screen, &t), go("b"));
    screen.key(Key::Char(']'), &t);
    let mut longer = both_live();
    longer
        .rows
        .push(row("z", "late", "web", true, [90_000, 1, 1, 1]));
    assert_eq!(marked(&mut screen, &longer), go("z"));
    let mut chosen = TokensScreen::open();
    chosen.key(Key::Char('j'), &t);
    chosen.key(Key::Char('k'), &t);
    for k in to_input {
        chosen.key(k, &t);
    }
    assert_eq!(marked(&mut chosen, &t), go("a"));
}

#[test]
fn the_row_marked_once_the_shown_one_has_left_is_held_in_its_turn() {
    let mut t = both_live();
    let mut screen = TokensScreen::open();
    assert_eq!(marked(&mut screen, &t), go("a"));
    t.rows.retain(|row| row.session != "a");
    assert_eq!(marked(&mut screen, &t), go("b"));
    t.rows
        .push(row("z", "late", "web", true, [1, 1, 1, 9_000_000]));
    assert_eq!(marked(&mut screen, &t), go("b"));
}
