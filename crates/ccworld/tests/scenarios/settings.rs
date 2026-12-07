//! Stories for the settings screen beyond its happy path: a save that fails, a hand edit of
//! the file while the screen is open, and the keys that wrap and close. It must not know how
//! the world is built.

use std::fs;

use ccworld::app::run::PREFS_CHECK_MS;
use ccworld::app::state::FLASH_MS;
use ccworld_term::Key;

use super::world::{State, World, start};

/// ADR19: a change that cannot be saved still applies for this run, says so for a few seconds
/// and then stops saying it; nothing is written.
#[test]
fn a_setting_that_cannot_be_saved_applies_and_flashes() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    let dir = w.prefs_path().parent().unwrap().to_path_buf();
    fs::write(dir, "a file where the directory goes").unwrap();
    w.tick_at(start());
    w.advance(2_000);
    w.press(Key::Char('s'));
    w.advance(1_000);
    w.press(Key::Char('l'));
    w.advance(1_000);
    w.shows("5-hour limit");
    assert!(
        w.term.screen.find("could not save settings").is_some(),
        "{}",
        w.brief("no flash", &[])
    );
    assert!(!w.prefs_path().exists());
    w.advance(FLASH_MS + 1_000);
    assert!(w.term.screen.find("could not save settings").is_none());
    w.shows("5-hour limit");
}

/// ADR19: a hand edit of the settings file is picked up within the check interval, shown on
/// the open screen and kept when the screen is closed and opened again.
#[test]
fn a_hand_edit_of_the_settings_file_reaches_the_open_screen() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(1_000);
    w.press(Key::Char('s'));
    w.advance(1_000);
    w.shows("auto (5-hour if your plan has one)");
    w.shows("on");
    fs::create_dir_all(w.prefs_path().parent().unwrap()).unwrap();
    fs::write(w.prefs_path(), r#"{"sea_ice":"7d","notifications":false}"#).unwrap();
    w.advance(PREFS_CHECK_MS + 1_000);
    w.shows("7-day limit");
    w.shows("off");
    w.press(Key::Esc);
    w.advance(1_000);
    w.press(Key::Char('s'));
    w.advance(1_000);
    w.shows("7-day limit");
    w.shows("off");
}

/// ADR19: the rows and the values wrap in both directions, and Esc, s and q each close the
/// screen without quitting.
#[test]
fn the_settings_keys_wrap_and_every_close_key_closes() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(1_000);
    w.press(Key::Char('s'));
    w.advance(1_000);
    w.press(Key::Char('k'));
    w.press(Key::Enter);
    w.advance(1_000);
    w.shows("off");
    w.press(Key::Down);
    w.press(Key::Left);
    w.advance(1_000);
    w.shows("7-day limit");
    w.press(Key::Right);
    w.press(Key::Char(' '));
    w.advance(1_000);
    w.shows("5-hour limit");
    w.press(Key::Char('j'));
    w.press(Key::Char('j'));
    w.press(Key::Up);
    w.press(Key::Right);
    w.advance(1_000);
    w.shows("on");
    for close in [Key::Esc, Key::Char('s'), Key::Char('q')] {
        w.shows("sea ice follows");
        w.press(close);
        w.advance(500);
        assert!(w.term.screen.find("sea ice follows").is_none());
        assert!(!w.app.quit_requested());
        w.press(Key::Char('s'));
        w.advance(500);
    }
}
