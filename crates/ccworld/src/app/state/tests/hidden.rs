//! Tests for keys in a window too small for the picture (R30): nothing but `q` and Ctrl-C acts,
//! an open rename editor keeps its text, and nothing is saved while the dialog cannot be seen.

use super::*;

/// The window of the tests below, one column and row short of the picture.
const SMALL: (u16, u16) = (135, 39);

/// The keys of the map, the editor and the settings screen that would each change something.
const KEYS: [Key; 16] = [
    Key::Char('n'),
    Key::Char('s'),
    Key::Char('w'),
    Key::Char('r'),
    Key::Char('x'),
    Key::Char(' '),
    Key::Tab,
    Key::BackTab,
    Key::Char('h'),
    Key::Char('j'),
    Key::Char('k'),
    Key::Char('l'),
    Key::Down,
    Key::Backspace,
    Key::Esc,
    Key::Enter,
];

#[test]
fn in_a_window_too_small_the_map_ignores_every_key_but_q_and_ctrl_c() {
    let dir = TempDir::new("app-hidden-map");
    let path = dir.path().join("names.json");
    let mut app = app(&path);
    let mut term = term();
    select(&mut app, "b");
    term.size = SMALL;
    let prefs = app.prefs();
    press(&mut app, &mut term, &KEYS);
    assert_eq!(app.selection.get(), Some("b"));
    assert!(!app.settings_open());
    assert_eq!(app.rename, None);
    assert_eq!(app.prefs(), prefs);
    assert_eq!(term.switches, Vec::<u32>::new());
    assert_eq!(app.pending_switch, BTreeMap::new());
    assert!(!app.quit_requested());
    assert!(!path.exists());
    assert!(!path.with_file_name("settings.json").exists());
    // Grown again, the keys that were ignored did not leave anything behind.
    term.size = (136, 40);
    press(&mut app, &mut term, &[Key::Char('x')]);
    assert!(!app.settings_open() && app.rename.is_none());
    press(&mut app, &mut term, &[Key::Char('s')]);
    assert!(app.settings_open());
}

#[test]
fn s_in_a_window_too_small_opens_nothing_and_a_later_key_saves_no_setting() {
    let dir = TempDir::new("app-hidden-s");
    let settings = dir.path().join("settings.json");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = term();
    term.size = SMALL;
    let prefs = app.prefs();
    press(&mut app, &mut term, &[Key::Char('s')]);
    assert!(!app.settings_open());
    let later = [Key::Char('x'), Key::Enter, Key::Char('l'), Key::Char(' ')];
    press(&mut app, &mut term, &later);
    assert_eq!(app.prefs(), prefs);
    assert!(!settings.exists());
    term.size = (136, 40);
    press(&mut app, &mut term, &later);
    assert!(!app.settings_open());
    assert_eq!(app.prefs(), prefs);
    assert!(!settings.exists());
}

#[test]
fn q_and_ctrl_c_quit_from_a_window_too_small_with_or_without_the_editor() {
    let dir = TempDir::new("app-hidden-quit");
    for key in [Key::Char('q'), Key::CtrlC] {
        for editing in [false, true] {
            let mut app = app(&dir.path().join("names.json"));
            let mut term = term();
            select(&mut app, "b");
            if editing {
                press(&mut app, &mut term, &[Key::Char('r')]);
            }
            term.size = SMALL;
            press(&mut app, &mut term, &[key]);
            assert!(app.quit_requested(), "{key:?} {editing}");
            assert_eq!(app.rename.is_some(), editing);
        }
    }
}

#[test]
fn a_hidden_rename_editor_takes_no_key_saves_nothing_and_keeps_its_text() {
    let dir = TempDir::new("app-hidden-editor");
    let path = dir.path().join("names.json");
    let mut app = app(&path);
    let mut term = term();
    select(&mut app, "b");
    press(
        &mut app,
        &mut term,
        &[Key::Char('r'), Key::Backspace, Key::Char('x')],
    );
    term.size = SMALL;
    let keys = [Key::Char('y'), Key::Char('a'), Key::Backspace, Key::Left];
    press(&mut app, &mut term, &keys);
    press(&mut app, &mut term, &[Key::Esc, Key::Enter, Key::Enter]);
    let editor = app.rename.as_ref().unwrap();
    assert_eq!((editor.id.as_str(), editor.buffer.as_str()), ("b", "x"));
    assert!(!app.quit_requested());
    assert!(!path.exists());
    assert_eq!(ship_name(&app, "b"), "b");
    assert_eq!(app.flash(NOW), None);
    // Large enough again, the editor is the one that was left and Enter saves its text.
    term.size = (136, 40);
    press(&mut app, &mut term, &[Key::Char('z')]);
    assert_eq!(app.rename.as_ref().map(|r| r.buffer.as_str()), Some("xz"));
    press(&mut app, &mut term, &[Key::Enter]);
    assert_eq!(app.rename, None);
    assert_eq!(NamesFile::load(path).get("b"), Some("xz"));
    assert_eq!(ship_name(&app, "b"), "xz");
}

#[test]
fn ctrl_c_cancels_the_editor_when_seen_and_a_second_one_quits() {
    let dir = TempDir::new("app-hidden-twice");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = term();
    select(&mut app, "b");
    press(&mut app, &mut term, &[Key::Char('r')]);
    term.size = SMALL;
    press(&mut app, &mut term, &[Key::Esc]);
    assert!(app.rename.is_some());
    term.size = (136, 40);
    press(&mut app, &mut term, &[Key::CtrlC]);
    assert_eq!(app.rename, None);
    assert!(!app.quit_requested());
    press(&mut app, &mut term, &[Key::CtrlC]);
    assert!(app.quit_requested());
}

fn paste(app: &mut App, term: &mut FakeTerminal, text: &str) {
    app.handle(&Input::Paste(text.to_owned()), term, NOW);
}

#[test]
fn a_paste_in_a_window_too_small_does_not_reach_the_editor_but_a_later_one_does() {
    let dir = TempDir::new("app-hidden-paste");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = term();
    select(&mut app, "b");
    press(
        &mut app,
        &mut term,
        &[Key::Char('r'), Key::Backspace, Key::Char('x')],
    );
    term.size = SMALL;
    paste(&mut app, &mut term, "yz");
    assert_eq!(app.rename.as_ref().map(|r| r.buffer.as_str()), Some("x"));
    assert!(!app.quit_requested());
    term.size = (136, 40);
    paste(&mut app, &mut term, "yz");
    assert_eq!(app.rename.as_ref().map(|r| r.buffer.as_str()), Some("xyz"));
}
