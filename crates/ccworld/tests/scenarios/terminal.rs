//! Stories for the window and the terminal: a window too small, a large one with text sizing,
//! the window gaining focus, and leaving from every screen. It must not know how the world is
//! built.

use ccworld_term::tty::LEAVE;
use ccworld_term::{Input, Key};

use super::world::{PANEL_ROW, PID, SID, State, World, start};

/// `text` as a scaled-text frame lays it out: each char is followed by the cell it covers.
fn spaced(text: &str) -> String {
    text.chars().flat_map(|c| [c, ' ']).collect()
}

const SMALL: &str = "window too small: need 136 x 40, have 100 x 30";

/// R30: a window under 136 x 40 gets one centred line and nothing else, through the real tick.
#[test]
fn a_window_too_small_shows_only_the_size_message() {
    let mut w = World::sized("idle", start() - 5_000, true, (100, 30), false);
    w.tick_at(start());
    w.advance(3_000);
    w.sees(15, SMALL);
    let busy: Vec<_> = (0..30)
        .filter(|&r| r != 15 && !w.row(r).is_empty())
        .collect();
    assert!(
        busy.is_empty(),
        "{}",
        w.brief("rows besides the message", &[])
    );
    assert!(w.term.screen.find("harbour").is_none());
}

/// R30: keys pressed in a window too small change nothing a person sees and do not quit; the
/// same keys count once the window is big enough.
#[test]
fn keys_in_a_window_too_small_are_harmless_and_work_after_it_grows() {
    let mut w = World::sized("idle", start() - 5_000, true, (136, 40), false);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(2_000);
    w.resize(100, 30);
    w.is_unknown();
    w.advance(1_000);
    w.sees(15, SMALL);
    for key in [
        Key::Tab,
        Key::BackTab,
        Key::Enter,
        Key::Left,
        Key::Down,
        Key::Char('x'),
    ] {
        w.press(key);
        w.advance(1_000);
        w.sees(15, SMALL);
        assert!(!w.app.quit_requested());
    }
    w.press(Key::Char('r'));
    w.advance(1_000);
    w.sees(15, SMALL);
    w.press(Key::Esc);
    w.advance(1_000);
    w.sees(15, SMALL);
    assert!(!w.app.quit_requested());
    w.resize(136, 40);
    w.know(&[("harbour", State::Idle, true)]);
    w.advance(2_000);
    w.sees(PANEL_ROW, "harbour ── idle");
    w.shows("harbour");
    assert!(w.term.screen.find("window too small").is_none());
    w.press(Key::Char('r'));
    w.advance(1_000);
    w.sees(PANEL_ROW + 1, "rename harbour: ");
}

/// R30: the picture comes back whole when the window grows from too small, and the message
/// is gone from every row.
#[test]
fn growing_from_too_small_to_full_size_redraws_the_whole_picture() {
    let mut w = World::sized("idle", start() - 5_000, true, (136, 40), false);
    w.resize(100, 30);
    w.tick_at(start());
    w.advance(2_000);
    w.sees(15, SMALL);
    w.resize(136, 40);
    w.know(&[("harbour", State::Idle, true)]);
    w.advance(2_000);
    w.sees(0, "1 session");
    w.sees(PANEL_ROW, "harbour ── idle");
    w.shows("harbour");
    assert!(w.term.screen.find("window too small").is_none());
    w.advance(10_000);
    w.sees(0, "1 session");
}

/// R30: in a 272 x 80 window with text sizing the picture is drawn fine, with its words,
/// and the usual keys still work.
#[test]
fn a_272_by_80_window_with_text_sizing_shows_the_fleet_and_takes_keys() {
    let mut w = World::sized("idle", start() - 5_000, true, (272, 80), true);
    w.tick_at(start());
    w.advance(3_000);
    let screen = &w.term.screen;
    assert!(
        screen.find(&spaced("harbour")).is_some(),
        "{}",
        w.brief("no name", &[])
    );
    assert!(screen.find(&spaced("1 session")).is_some());
    assert!(screen.find("window too small").is_none());
    w.press(Key::Char('r'));
    w.advance(1_000);
    let found = w.term.screen.find(&spaced("rename harbour: "));
    assert!(found.is_some(), "{}", w.brief("no editor", &[]));
}

/// ADR12: the settings screen opens and closes in a 272 x 80 window with text sizing.
#[test]
fn the_settings_screen_opens_and_closes_in_a_272_by_80_window() {
    let mut w = World::sized("idle", start() - 5_000, true, (272, 80), true);
    w.tick_at(start());
    w.advance(2_000);
    w.press(Key::Char('s'));
    w.advance(1_000);
    for words in ["sea ice follows", "notifications", "file: "] {
        let found = w.term.screen.find(words);
        assert!(
            found.is_some(),
            "{}",
            w.brief(&format!("no {words:?}"), &[])
        );
    }
    w.press(Key::Esc);
    w.advance(1_000);
    assert!(w.term.screen.find("sea ice follows").is_none());
    assert!(w.term.screen.find(&spaced("harbour")).is_some());
}

/// R16: when the window of a finished session gains focus the ship is looked at and anchors,
/// and the done label and the count go.
#[test]
fn focus_in_on_a_done_ships_window_anchors_it() {
    let mut w = World::new("idle", start() - 5_000, false);
    w.tick_at(start());
    w.advance(1_000);
    w.is_unknown();
    w.session("busy", w.now.get());
    w.advance(4_000);
    w.session("idle", w.now.get());
    w.advance(1_000);
    w.shows("harbour done");
    w.is(State::Done);
    w.advance(3_000);
    w.shows("harbour done");
    w.term.focused = vec![PID];
    w.term.keys.push_back(Input::FocusGained);
    w.is_unknown();
    w.advance(3_000);
    let still = w.term.screen.find("done");
    assert!(still.is_none(), "{}", w.brief("still done", &[]));
    w.sees(PANEL_ROW, "harbour ── idle");
    w.sees(0, "0 need you");
}

/// R60: leaving from the settings screen, by Ctrl-C and by a signal, gives the terminal back.
#[test]
fn leaving_from_the_settings_screen_restores_the_terminal() {
    for by_signal in [false, true] {
        let mut w = World::new("idle", start() - 5_000, true);
        w.know(&[("harbour", State::Idle, true)]);
        w.tick_at(start());
        w.advance(2_000);
        w.press(Key::Char('s'));
        w.advance(1_000);
        w.shows("sea ice follows");
        let before = w.term.writes.len();
        if by_signal {
            w.term.signalled = Some(15);
            w.run_loop();
        } else {
            w.press(Key::CtrlC);
            w.advance(1_000);
            assert!(w.app.quit_requested());
        }
        w.close();
        assert_eq!(w.term.writes[before..], [LEAVE.to_vec()]);
        assert!(!w.term.screen.alt_screen());
        assert!(w.term.screen.cursor_visible());
    }
}

/// R60: Ctrl-C inside the rename editor closes the editor only; a second one quits, and a
/// signal ends the loop from inside the editor; either way the terminal is given back and
/// nothing is saved.
#[test]
fn leaving_from_inside_rename_restores_the_terminal() {
    for by_signal in [false, true] {
        let mut w = World::new("idle", start() - 5_000, true);
        w.know(&[("harbour", State::Idle, true)]);
        w.tick_at(start());
        w.advance(2_000);
        w.press(Key::Char('r'));
        w.press(Key::Char('x'));
        w.advance(1_000);
        w.sees(PANEL_ROW + 1, "rename harbour: ");
        let before = w.term.writes.len();
        if by_signal {
            w.term.signalled = Some(2);
            w.run_loop();
        } else {
            w.press(Key::CtrlC);
            w.advance(1_000);
            assert!(!w.app.quit_requested());
            w.press(Key::CtrlC);
            w.advance(1_000);
            assert!(w.app.quit_requested());
        }
        w.close();
        assert_eq!(w.term.writes.last(), Some(&LEAVE.to_vec()));
        assert!(w.term.writes.len() > before);
        assert!(!w.term.screen.alt_screen());
        assert_eq!(w.names_on_disk().get(SID), None);
    }
}
