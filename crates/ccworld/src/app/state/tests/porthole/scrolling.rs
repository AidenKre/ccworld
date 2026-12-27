//! Scrolling in the porthole: what moves the box's own view, what is asked of the session, and
//! when the session is sent back to its live end.

use ccworld_term::Scroll;

use super::*;

/// A screen of rows `line 1` to `line n`, on the alternate screen if `scrolls`.
fn rows(n: usize, scrolls: bool) -> ScreenText {
    let text: Vec<String> = (1..=n)
        .map(|at| ["line ", &at.to_string()].concat())
        .collect();
    let mut screen = screen_of(&text.join("\r\n"), 7);
    screen.scrolls = scrolls;
    screen
}

/// The porthole open on a screen of `n` rows, in a window whose box has room for 31.
fn over(n: usize, scrolls: bool) -> (App, FakeTerminal, TempDir) {
    let (mut app, mut term, dir) = opened();
    answer(&mut app, &mut term, Ok(rows(n, scrolls)));
    (app, term, dir)
}

fn asked(term: &FakeTerminal) -> Vec<Scroll> {
    assert!(term.scrolls.iter().all(|s| (s.0, s.1) == (PID, 7)));
    term.scrolls.iter().map(|s| s.2).collect()
}

/// The first and last rows the box shows.
fn shows(app: &mut App) -> (u32, u32) {
    let text = drawn(app);
    let numbers: Vec<u32> = text
        .split("line ")
        .skip(1)
        .filter_map(|after| {
            let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        })
        .collect();
    (numbers[0], numbers[numbers.len() - 1])
}

fn times(app: &mut App, term: &mut FakeTerminal, key: Key, n: usize) {
    press(app, term, &vec![key; n]);
}

#[test]
fn a_cut_screen_is_walked_to_its_top_before_the_session_is_asked() {
    for (up, down) in [(Key::Up, Key::Down), (Key::Char('k'), Key::Char('j'))] {
        let (mut app, mut term, _dir) = over(36, true);
        assert_eq!(shows(&mut app), (6, 36));
        press(&mut app, &mut term, &[up]);
        assert_eq!(shows(&mut app), (5, 35));
        times(&mut app, &mut term, up, 4);
        assert_eq!(shows(&mut app), (1, 31));
        assert_eq!(asked(&term), []);
        times(&mut app, &mut term, up, 2);
        assert_eq!(asked(&term), [Scroll::LineUp; 2]);
        // Down is the reverse: the session first, then the view.
        times(&mut app, &mut term, down, 2);
        assert_eq!(shows(&mut app), (1, 31));
        assert_eq!(asked(&term)[2..], [Scroll::LineDown; 2]);
        press(&mut app, &mut term, &[down]);
        assert_eq!(shows(&mut app), (2, 32));
        assert_eq!(asked(&term).len(), 4);
    }
}

#[test]
fn at_the_bottom_of_a_scrolled_session_down_is_still_passed_on() {
    let (mut app, mut term, _dir) = over(10, true);
    press(&mut app, &mut term, &[Key::Up, Key::Down, Key::Down]);
    assert_eq!(
        asked(&term),
        [Scroll::LineUp, Scroll::LineDown, Scroll::LineDown]
    );
}

#[test]
fn a_page_is_the_box_in_the_view_and_a_page_of_the_session_beyond_it() {
    let (mut app, mut term, _dir) = over(100, true);
    press(&mut app, &mut term, &[Key::PageUp]);
    assert_eq!(shows(&mut app), (40, 70));
    times(&mut app, &mut term, Key::PageUp, 2);
    assert_eq!(shows(&mut app), (1, 31));
    assert_eq!(asked(&term), []);
    press(&mut app, &mut term, &[Key::PageUp, Key::PageDown]);
    assert_eq!(asked(&term), [Scroll::PageUp, Scroll::PageDown]);
    press(&mut app, &mut term, &[Key::PageDown]);
    assert_eq!(shows(&mut app), (31, 61));
    assert_eq!(asked(&term).len(), 2);
}

#[test]
fn end_or_g_goes_back_to_the_live_end_and_sends_only_if_the_session_moved() {
    for end in [Key::End, Key::Char('G')] {
        let (mut app, mut term, _dir) = over(36, true);
        times(&mut app, &mut term, Key::Up, 3);
        press(&mut app, &mut term, &[end]);
        assert_eq!(shows(&mut app), (6, 36));
        assert_eq!(asked(&term), []);
        times(&mut app, &mut term, Key::Up, 6);
        press(&mut app, &mut term, &[end, end]);
        assert_eq!(shows(&mut app), (6, 36));
        assert_eq!(asked(&term), [Scroll::LineUp, Scroll::End]);
        // Back at the end, down has nowhere to go.
        press(&mut app, &mut term, &[Key::Down, Key::PageDown]);
        assert_eq!(asked(&term).len(), 2);
    }
}

#[test]
fn a_session_not_on_the_alternate_screen_is_asked_nothing_and_the_box_says_so() {
    let (mut app, mut term, _dir) = over(33, false);
    times(&mut app, &mut term, Key::Up, 2);
    assert_eq!(shows(&mut app), (1, 31));
    assert!(!drawn(&mut app).contains("no more to show"));
    press(&mut app, &mut term, &[Key::Up]);
    assert!(drawn(&mut app).contains("no more to show"));
    press(&mut app, &mut term, &[Key::PageUp, Key::Down]);
    assert!(!drawn(&mut app).contains("no more to show"));
    press(&mut app, &mut term, &[Key::End, Key::Down, Key::Char('i')]);
    assert_eq!(asked(&term), []);
}

#[test]
fn without_a_screen_or_after_typing_stopped_no_key_scrolls() {
    let (mut app, mut term, _dir) = opened();
    press(&mut app, &mut term, &[Key::Up, Key::PageUp]);
    assert_eq!(term.scrolls, []);
    let (mut app, mut term, _dir) = typing();
    let why = "no answer came";
    app.handle(&Input::SendFailed { pid: PID, why }, &mut term, NOW);
    answer(&mut app, &mut term, Ok(rows(3, true)));
    press(&mut app, &mut term, &[Key::Up, Key::Char('k')]);
    assert_eq!(term.scrolls, []);
}

#[test]
fn starting_to_type_sends_a_scrolled_session_back_first() {
    let (mut app, mut term, _dir) = over(36, true);
    times(&mut app, &mut term, Key::Up, 6);
    press(&mut app, &mut term, &[Key::Char('i')]);
    assert_eq!(asked(&term), [Scroll::LineUp, Scroll::End]);
    assert!(app.porthole_typing());
    assert_eq!(shows(&mut app), (6, 36));
}

#[test]
fn page_keys_and_arrows_typed_go_to_the_session_as_keys() {
    let (mut app, mut term, _dir) = typing();
    let keys = [
        Key::PageUp,
        Key::PageDown,
        Key::Up,
        Key::Down,
        Key::Char('G'),
    ];
    press(&mut app, &mut term, &keys);
    let want = keys.map(|k| (PID, 7, Typed::Key(k)));
    assert_eq!(term.typed, want);
    assert_eq!(term.scrolls, []);
}

#[test]
fn a_box_out_of_sight_or_too_small_sends_the_session_back_once() {
    let (mut app, mut term, _dir) = over(3, true);
    press(&mut app, &mut term, &[Key::Up]);
    app.handle(&Input::FocusLost, &mut term, NOW);
    assert_eq!(asked(&term), [Scroll::LineUp]);
    app.sight.check(NOW);
    app.handle(&Input::Visibility { hidden: true }, &mut term, NOW);
    app.poll_porthole(&mut term, NOW + 500);
    assert_eq!(asked(&term), [Scroll::LineUp, Scroll::End]);

    let (mut app, mut term, _dir) = over(3, true);
    press(&mut app, &mut term, &[Key::Up]);
    term.size = (100, 30);
    app.poll_porthole(&mut term, NOW);
    app.poll_porthole(&mut term, NOW + 500);
    assert_eq!(asked(&term), [Scroll::LineUp, Scroll::End]);
}

#[test]
fn a_window_bound_anew_or_a_failed_send_forgets_the_scroll() {
    let (mut app, mut term, _dir) = over(3, true);
    press(&mut app, &mut term, &[Key::Up]);
    let mut screen = rows(3, true);
    screen.window = 8;
    answer(&mut app, &mut term, Ok(screen));
    press(&mut app, &mut term, &[Key::End, Key::Down]);
    assert_eq!(term.scrolls.len(), 1);

    let (mut app, mut term, _dir) = over(3, true);
    press(&mut app, &mut term, &[Key::Up]);
    let why = "no answer came";
    app.handle(&Input::SendFailed { pid: PID, why }, &mut term, NOW);
    answer(&mut app, &mut term, Ok(rows(3, true)));
    press(&mut app, &mut term, &[Key::End]);
    assert_eq!(term.scrolls.len(), 1);
}

#[test]
fn closing_leaves_the_way_back_to_the_terminal_which_is_told_to_forget() {
    let (mut app, mut term, _dir) = over(3, true);
    press(&mut app, &mut term, &[Key::Up, Key::Char('p')]);
    assert!(!app.porthole_open());
    assert_eq!(term.screen_closes, 1);
}

#[test]
fn a_scrolled_screen_is_owed_a_frame_and_asked_again_soon() {
    let (mut app, mut term, _dir) = over(3, true);
    // The screen has been still for a while.
    for _ in 0..4 {
        answer(&mut app, &mut term, Ok(rows(3, true)));
    }
    press(&mut app, &mut term, &[Key::Up]);
    app.poll_porthole(&mut term, NOW + 200);
    assert_eq!(term.screen_asks, [PID, PID]);
    answer(&mut app, &mut term, Ok(rows(4, true)));
    assert!(app.take_echo());
}

#[test]
fn walk_keys_in_the_porthole_do_not_move_the_ship_selection() {
    let (mut app, mut term, _dir) = over(3, true);
    let before = app.selection.get().map(str::to_owned);
    for key in ['j', 'k', 'h', 'l', 'G'] {
        press(&mut app, &mut term, &[Key::Char(key)]);
    }
    press(&mut app, &mut term, &[Key::Up, Key::Down, Key::PageUp]);
    assert_eq!(app.selection.get().map(str::to_owned), before);
    assert!(app.porthole_open());
}
