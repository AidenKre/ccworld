//! The mouse in the porthole: which clicks reach the session, at which of its cells, and what
//! the wheel does.

use ccworld_term::{Mouse, MouseAction, Scroll};

use super::*;

/// In a 136 x 40 window the screen is shown from column 6, row 4, in 124 x 31 cells.
const LEFT: u16 = 6;
const TOP: u16 = 4;

/// 50 rows, of which the box shows the last 31, on the alternate screen.
fn tall() -> ScreenText {
    let rows: Vec<String> = (0..50).map(|n| format!("row {n}")).collect();
    let mut screen = screen_of(&rows.join("\r\n"), 7);
    screen.scrolls = true;
    screen
}

fn over_tall() -> (App, FakeTerminal, TempDir) {
    let (mut app, mut term, dir) = opened();
    answer(&mut app, &mut term, Ok(tall()));
    press(&mut app, &mut term, &[Key::Char('i')]);
    assert!(app.porthole_typing());
    (app, term, dir)
}

fn mouse(app: &mut App, term: &mut FakeTerminal, at: (u16, u16), action: MouseAction) {
    app.handle(&Input::Mouse(Mouse { at, action }), term, NOW);
}

fn click(at: (u16, u16), button: u8, pressed: bool) -> (u32, u64, Typed) {
    let what = Typed::Click {
        at,
        button,
        pressed,
    };
    (PID, 7, what)
}

#[test]
fn a_click_reaches_the_cell_of_the_window_shown_there() {
    let (mut app, mut term, _dir) = over_tall();
    // The top left and bottom right of the part that shows the screen.
    for at in [(LEFT, TOP), (LEFT + 123, TOP + 30)] {
        mouse(&mut app, &mut term, at, MouseAction::Press(0));
        mouse(&mut app, &mut term, at, MouseAction::Release(0));
    }
    assert_eq!(
        term.typed,
        [
            click((0, 19), 0, true),
            click((0, 19), 0, false),
            click((123, 49), 0, true),
            click((123, 49), 0, false),
        ]
    );
}

#[test]
fn a_click_outside_the_shown_screen_goes_nowhere() {
    let (mut app, mut term, _dir) = over_tall();
    // Left of it, right of it, on the title, on the key line, and on the harbour.
    for at in [
        (LEFT - 1, TOP),
        (LEFT + 124, TOP),
        (LEFT, TOP - 1),
        (LEFT, TOP + 31),
        (0, 0),
    ] {
        mouse(&mut app, &mut term, at, MouseAction::Press(0));
        mouse(&mut app, &mut term, at, MouseAction::Release(0));
    }
    assert_eq!(term.typed, []);
    // Nor does a row under a screen shorter than the box.
    answer(&mut app, &mut term, Ok(screen_of("one\r\n", 7)));
    mouse(&mut app, &mut term, (LEFT, TOP + 1), MouseAction::Press(0));
    assert_eq!(term.typed, []);
}

#[test]
fn a_button_that_went_down_on_the_screen_comes_up_there_too() {
    let (mut app, mut term, _dir) = over_tall();
    mouse(&mut app, &mut term, (LEFT + 2, TOP), MouseAction::Press(2));
    mouse(&mut app, &mut term, (0, 0), MouseAction::Release(2));
    // A second release, and one of a button that is not down, say nothing.
    mouse(&mut app, &mut term, (LEFT, TOP), MouseAction::Release(2));
    mouse(&mut app, &mut term, (LEFT, TOP), MouseAction::Release(0));
    assert_eq!(
        term.typed,
        [click((2, 19), 2, true), click((2, 19), 2, false)]
    );
}

#[test]
fn the_wheel_scrolls_while_typing_and_a_click_follows_the_view() {
    let (mut app, mut term, _dir) = over_tall();
    app.take_echo();
    mouse(&mut app, &mut term, (LEFT, TOP), MouseAction::WheelUp);
    mouse(&mut app, &mut term, (LEFT, TOP), MouseAction::WheelUp);
    assert!(app.take_echo(), "the view moved");
    assert_eq!(term.scrolls, [], "the box's own view moves first");
    mouse(&mut app, &mut term, (LEFT, TOP), MouseAction::Press(0));
    assert_eq!(term.typed, [click((0, 17), 0, true)]);
    mouse(&mut app, &mut term, (LEFT, TOP), MouseAction::WheelDown);
    mouse(&mut app, &mut term, (LEFT, TOP), MouseAction::Press(0));
    assert_eq!(term.typed.last(), Some(&click((0, 18), 0, true)));
    // At the top of the view the session is asked.
    for _ in 0..20 {
        mouse(&mut app, &mut term, (LEFT, TOP), MouseAction::WheelUp);
    }
    assert_eq!(term.scrolls.last(), Some(&(PID, 7, Scroll::LineUp)));
    app.take_echo();
    press(&mut app, &mut term, &[Key::Char('a')]);
    assert!(app.take_echo(), "typing is seen at the bottom");
    mouse(&mut app, &mut term, (LEFT, TOP), MouseAction::Press(0));
    assert_eq!(term.typed.last(), Some(&click((0, 19), 0, true)));
}

#[test]
fn while_looking_or_after_typing_stopped_the_mouse_does_nothing() {
    let (mut app, mut term, _dir) = opened();
    answer(&mut app, &mut term, Ok(tall()));
    let use_it = |app: &mut App, term: &mut FakeTerminal| {
        mouse(app, term, (LEFT, TOP), MouseAction::Press(0));
        mouse(app, term, (LEFT, TOP), MouseAction::Release(0));
        mouse(app, term, (LEFT, TOP), MouseAction::WheelUp);
    };
    use_it(&mut app, &mut term);
    press(&mut app, &mut term, &[Key::Char('i'), Key::Ctrl(']')]);
    use_it(&mut app, &mut term);
    assert_eq!(term.typed, []);
    assert_eq!(term.scrolls, []);
}

#[test]
fn a_window_too_small_takes_no_click() {
    let (mut app, mut term, _dir) = over_tall();
    term.size = (100, 30);
    mouse(&mut app, &mut term, (LEFT, TOP), MouseAction::Press(0));
    assert_eq!(term.typed, []);
    assert!(!app.porthole_typing());
}

#[test]
fn the_key_line_names_clicks_only_for_a_screen_they_are_sent_to() {
    let (mut app, mut term, _dir) = over_tall();
    assert!(drawn(&mut app).contains("keys, pastes, clicks go to this session"));
    answer(&mut app, &mut term, Ok(screen_of("plain\r\n", 7)));
    assert!(drawn(&mut app).contains("every key and paste goes to this session"));
}
