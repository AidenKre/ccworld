//! Tests for the rename editor: opening, saving, clearing and cancelling it.

use super::*;

#[test]
fn rename_saves_to_disk_then_shows_the_name() {
    let dir = TempDir::new("app-rename");
    let path = dir.path().join("names.json");
    let mut app = app(&path);
    let mut term = term();
    select(&mut app, "b");
    assert_eq!(ship_name(&app, "b"), "b");
    press(&mut app, &mut term, &[Key::Char('r')]);
    let editor = app.rename.as_ref().unwrap();
    assert_eq!((editor.id.as_str(), editor.buffer.as_str()), ("b", "b"));
    press(&mut app, &mut term, &[Key::Backspace, Key::Char('x')]);
    assert!(!path.exists());
    press(&mut app, &mut term, &[Key::Enter]);
    assert_eq!(app.rename, None);
    assert_eq!(NamesFile::load(path).get("b"), Some("x"));
    assert_eq!(ship_name(&app, "b"), "x");
    assert_eq!(term.switches, Vec::<u32>::new());
    assert_eq!(app.flash(NOW), None);
}

#[test]
fn clearing_a_rename_removes_it_from_disk_and_screen() {
    let dir = TempDir::new("app-clear");
    let path = dir.path().join("names.json");
    let mut app = app(&path);
    let mut term = term();
    select(&mut app, "b");
    press(
        &mut app,
        &mut term,
        &[Key::Char('r'), Key::Char('y'), Key::Enter],
    );
    assert_eq!(ship_name(&app, "b"), "by");
    press(&mut app, &mut term, &[Key::Char('r')]);
    press(&mut app, &mut term, &[Key::Backspace, Key::Backspace]);
    press(&mut app, &mut term, &[Key::Enter]);
    assert_eq!(NamesFile::load(path).get("b"), None);
    assert_eq!(ship_name(&app, "b"), "b");
}

#[test]
fn escape_closes_the_editor_and_writes_nothing() {
    let dir = TempDir::new("app-esc");
    let path = dir.path().join("names.json");
    let mut app = app(&path);
    let mut term = term();
    select(&mut app, "b");
    press(
        &mut app,
        &mut term,
        &[Key::Char('r'), Key::Char('z'), Key::Esc],
    );
    assert_eq!(app.rename, None);
    assert!(!path.exists());
    assert_eq!(ship_name(&app, "b"), "b");
    // `b` lies in the last row: `j` goes round to the first, to `c`, which is nearer `b`'s column
    // than `a`, and back down to `b`; the walk never stops on the lighthouse.
    press(&mut app, &mut term, &[Key::Char('j')]);
    assert!(!app.selection.on_lighthouse());
    assert_eq!(app.selection.get(), Some("c"));
    press(&mut app, &mut term, &[Key::Char('j')]);
    assert_eq!(app.selection.get(), Some("b"));
}

#[test]
fn a_failed_save_flashes_and_keeps_the_old_name() {
    let dir = TempDir::new("app-nosave");
    let blocker = dir.write("blocker", "a regular file");
    let mut app = app(&blocker.join("names.json"));
    let mut term = term();
    select(&mut app, "b");
    press(
        &mut app,
        &mut term,
        &[Key::Char('r'), Key::Char('x'), Key::Enter],
    );
    assert_eq!(app.rename, None);
    assert_eq!(ship_name(&app, "b"), "b");
    let flash = app.flash(NOW).unwrap_or_default();
    assert!(flash.starts_with("could not save the name: "), "{flash}");
    assert!(!app.quit_requested());
}

#[test]
fn q_is_typed_and_ctrl_c_cancels_while_renaming() {
    let dir = TempDir::new("app-qtype");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = term();
    select(&mut app, "b");
    press(&mut app, &mut term, &[Key::Char('r'), Key::Char('q')]);
    assert_eq!(app.rename.as_ref().map(|r| r.buffer.as_str()), Some("bq"));
    assert!(!app.quit_requested());
    press(&mut app, &mut term, &[Key::CtrlC]);
    assert_eq!(app.rename, None);
    assert!(!app.quit_requested());
}

#[test]
fn enter_on_an_unchanged_rename_cancels_and_pins_nothing() {
    let dir = TempDir::new("app-same");
    let path = dir.path().join("names.json");
    let mut app = app(&path);
    let mut term = term();
    select(&mut app, "b");
    press(&mut app, &mut term, &[Key::Char('r'), Key::Enter]);
    assert_eq!(app.rename, None);
    assert!(!path.exists());
    assert_eq!(app.names.get("b"), None);
    let retyped = [Key::Char('r'), Key::Char('x'), Key::Backspace, Key::Enter];
    press(&mut app, &mut term, &retyped);
    assert_eq!(app.rename, None);
    assert!(!path.exists());
    assert_eq!(app.flash(NOW), None);
}
