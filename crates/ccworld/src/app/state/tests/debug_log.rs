//! Tests for what input tells the debug log: key names by mode, pastes and renames by length,
//! resizes, and that nothing a person typed reaches the file.

use super::trace::{Mode, key_name, log_rename};
use super::*;
use crate::debug::Level;
use crate::debug::capture::{capture, capture_own};

#[test]
fn a_command_character_is_named_by_itself_and_any_other_is_just_char() {
    for (c, name) in [
        ('q', "q"),
        ('h', "h"),
        ('j', "j"),
        ('k', "k"),
        ('l', "l"),
        ('L', "L"),
        ('o', "o"),
        ('s', "s"),
        ('r', "r"),
        (' ', "space"),
    ] {
        assert_eq!(key_name(Key::Char(c), Mode::Fleet), name);
        assert_eq!(key_name(Key::Char(c), Mode::Settings), name);
        assert_eq!(key_name(Key::Char(c), Mode::Small), name);
    }
    for c in ['x', 'Q', '9', 'é', '/'] {
        assert_eq!(key_name(Key::Char(c), Mode::Fleet), "char", "{c}");
    }
}

#[test]
fn a_character_typed_into_the_rename_editor_is_never_named() {
    for c in ['q', 'j', 'x', 'é', ' '] {
        assert_eq!(key_name(Key::Char(c), Mode::Rename), "char", "{c}");
    }
}

#[test]
fn the_other_keys_are_named_for_what_they_are() {
    let names = [
        (Key::Enter, "Enter"),
        (Key::Tab, "Tab"),
        (Key::BackTab, "BackTab"),
        (Key::Esc, "Esc"),
        (Key::Backspace, "Backspace"),
        (Key::Up, "Up"),
        (Key::Down, "Down"),
        (Key::Left, "Left"),
        (Key::Right, "Right"),
        (Key::CtrlC, "CtrlC"),
    ];
    for (key, name) in names {
        assert_eq!(key_name(key, Mode::Fleet), name);
        assert_eq!(key_name(key, Mode::Rename), name);
    }
}

#[test]
fn the_modes_have_their_own_names() {
    let names: Vec<&str> = [
        Mode::Fleet,
        Mode::Rename,
        Mode::Settings,
        Mode::Usage,
        Mode::Small,
    ]
    .iter()
    .map(|m| m.name())
    .collect();
    assert_eq!(names, ["fleet", "rename", "settings", "usage", "small"]);
}

#[test]
fn the_app_knows_which_mode_the_keys_hit() {
    let dir = TempDir::new("app-mode");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = term();
    select(&mut app, "b");
    assert_eq!(app.mode(&term), Mode::Fleet);
    press(&mut app, &mut term, &[Key::Char('s')]);
    assert_eq!(app.mode(&term), Mode::Settings);
    press(&mut app, &mut term, &[Key::Esc, Key::Char('r')]);
    assert_eq!(app.mode(&term), Mode::Rename);
    term.size = (10, 3);
    assert_eq!(app.mode(&term), Mode::Small);
}

#[test]
fn a_key_over_the_token_table_is_written_with_its_own_mode() {
    let dir = TempDir::new("app-mode-usage");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = term();
    press(&mut app, &mut term, &[Key::Char('u')]);
    let got = capture_own(Level::Trace, || press(&mut app, &mut term, &[Key::Tab]));
    let lines = got.find("keys", "key", r#""key":"Tab""#);
    assert!(
        lines[0].ends_with(r#""fields":{"key":"Tab","mode":"usage"}}"#),
        "{lines:?}"
    );
}

#[test]
fn a_rename_is_written_with_the_length_of_the_name_and_never_the_name() {
    let got = capture(Level::Info, || {
        log_rename("rnmxk7m1-0000-aaaa", Some("Zebra Migration Plan"), true);
        log_rename("rnmxk7m2-0000-aaaa", None, true);
        log_rename("rnmxk7m3-0000-aaaa", Some("x"), false);
    });
    let set = got.find("app", "rename", "rnmxk7m1");
    assert!(
        set[0].ends_with(
            r#""fields":{"id":"rnmxk7m1","action":"set","name":"<20 chars>","saved":true}}"#
        ),
        "{set:?}"
    );
    let clear = got.find("app", "rename", "rnmxk7m2");
    assert!(
        clear[0].ends_with(r#""fields":{"id":"rnmxk7m2","action":"clear","saved":true}}"#),
        "{clear:?}"
    );
    let failed = got.find("app", "rename", "rnmxk7m3");
    assert!(failed[0].contains(r#""saved":false"#), "{failed:?}");
    assert!(!got.text().contains("Zebra"), "{}", got.text());
}

#[test]
fn saving_a_rename_in_the_editor_logs_it_and_the_typed_name_stays_out() {
    let dir = TempDir::new("app-rename-log");
    let path = dir.path().join("names.json");
    let mut app = app(&path);
    let mut term = term();
    select(&mut app, "b");
    let typed = "Quokka-Harbour-Audit";
    let got = capture(Level::Trace, || {
        press(&mut app, &mut term, &[Key::Char('r'), Key::Backspace]);
        for c in typed.chars() {
            press(&mut app, &mut term, &[Key::Char(c)]);
        }
        app.handle(&Input::Paste("Wombat Ledger".to_owned()), &mut term, NOW);
        press(&mut app, &mut term, &[Key::Enter]);
    });
    // The editor cuts a long name, so the length is the saved name's, not the typed total.
    let kept = NamesFile::load(path.clone())
        .get("b")
        .unwrap()
        .chars()
        .count();
    assert!(kept > 0);
    let saved = got.find("app", "rename", r#""id":"b""#);
    assert!(
        saved.iter().any(|l| l.contains(&format!(
            r#""action":"set","name":"<{kept} chars>","saved":true"#
        ))),
        "{saved:?}"
    );
    let pasted = got.find("keys", "paste", r#""text":"<13 chars>""#);
    assert!(
        pasted[0].ends_with(r#""fields":{"mode":"rename","text":"<13 chars>"}}"#),
        "{pasted:?}"
    );
    let text = got.text();
    for private in [
        "Quokka",
        "Harbour",
        "Audit",
        "Wombat",
        "Ledger",
        &path.display().to_string(),
    ] {
        assert!(!text.contains(private), "{private}");
    }
    assert!(
        got.find("keys", "key", r#""key":"char","mode":"rename""#)
            .len()
            >= typed.len()
    );
    assert!(!text.contains(r#""key":"Q""#));
}

#[test]
fn a_resize_is_written_with_the_new_size_at_info_and_keys_only_at_trace() {
    let dir = TempDir::new("app-resize-log");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = term();
    let got = capture(Level::Info, || {
        app.handle(
            &Input::Resize {
                cols: 4321,
                rows: 1234,
            },
            &mut term,
            NOW,
        );
        press(&mut app, &mut term, &[Key::Tab]);
    });
    let lines = got.find("app", "resize", "4321");
    assert!(
        lines[0].ends_with(r#""fields":{"cols":4321,"rows":1234}}"#)
            && lines[0].contains(r#""level":"info""#),
        "{lines:?}"
    );
    assert_eq!(got.find("keys", "key", "").len(), 0, "{:?}", got.lines);
}
