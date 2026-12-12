//! Tests of the snow setting reaching the harbour: from the file at start, from the settings
//! screen, and from a hand edit (docs/decisions/0126).

use super::*;
use crate::world::snowfall::Snow;

const ID: &str = "snowpref-0000-4000-8000-000000000001";

/// An app started over a settings file holding `json`; the rig's own apps have the snow off.
fn app_with(r: &Rig, json: &str) -> App {
    let names = r.paths.names_file();
    r.dir.write("state/settings.json", json);
    let prefs = PrefsFile::load(names.with_file_name("settings.json"));
    let names = NamesFile::load(names);
    App::new(AppParts {
        fleet: Fleet::new(names.all(), START),
        names,
        notifier: Notifier::new(START),
        started_ms: START,
        date: Box::new(|_| None),
        prefs,
        uid: std::fs::metadata(r.dir.path()).unwrap().uid(),
        home: String::new(),
    })
}

#[test]
fn the_snow_in_the_file_is_the_snow_the_app_starts_with() {
    let r = rig("snow-pref-start");
    for (json, want) in [
        ("{}", Snow::Normal),
        (r#"{"snow":"light"}"#, Snow::Light),
        (r#"{"snow":"extra"}"#, Snow::ExtraHeavy),
        (r#"{"snow":"blizzard"}"#, Snow::Normal),
    ] {
        assert_eq!(app_with(&r, json).composer.snow(), want, "{json}");
    }
}

#[test]
fn a_change_on_the_snow_row_takes_effect_at_once_and_is_saved() {
    let r = rig("snow-pref-screen");
    r.session(41, ID);
    let mut app = app_with(&r, "{}");
    let (mut src, mut term) = (r.sources(), r.term());
    app.tick(&mut src, &mut term, START).unwrap();
    app.handle(&Input::Key(Key::Char('s')), &mut term, START);
    for _ in 0..4 {
        app.handle(&Input::Key(Key::Char('j')), &mut term, START);
    }
    app.handle(&Input::Key(Key::Char('l')), &mut term, START);
    assert_eq!(app.composer.snow(), Snow::Heavy);
    app.handle(&Input::Key(Key::Char('h')), &mut term, START);
    app.handle(&Input::Key(Key::Char('h')), &mut term, START);
    app.handle(&Input::Key(Key::Char('h')), &mut term, START);
    assert_eq!(app.composer.snow(), Snow::Off);
    let text = crate::testutil::read(&r.paths.names_file().with_file_name("settings.json"));
    assert!(text.unwrap().contains(r#""snow": "off""#));
}

#[test]
fn a_hand_edit_of_the_snow_takes_effect_when_the_file_is_checked_again() {
    let r = rig("snow-pref-edit");
    let mut app = app_with(&r, "{}");
    assert_eq!(app.composer.snow(), Snow::Normal);
    r.dir
        .write("state/settings.json", r#"{"snow":"heavy","zz":1}"#);
    app.take_prefs_change();
    assert_eq!(app.composer.snow(), Snow::Heavy);
    r.dir
        .write("state/settings.json", r#"{"snow":"off","zz":22}"#);
    app.take_prefs_change();
    assert_eq!(app.composer.snow(), Snow::Off);
}

#[test]
fn with_the_snow_off_in_the_file_the_loop_waits_as_it_did_before_the_snow_had_levels() {
    // 20 ticks make 20 polls: the first at once, each other a whole tick long, and no frame
    // between ticks.
    let r = rig("snow-pref-off");
    r.session(41, ID);
    let mut app = app_with(&r, r#"{"snow":"off"}"#);
    let (mut src, mut term) = (r.sources(), r.term());
    r.run(&mut app, &mut src, &mut term, 20).unwrap();
    let mut want = vec![0];
    want.extend([200; 19]);
    assert_eq!(term.waits, want);
    assert_eq!(term.fake.frames.len(), 20);
    assert!(!app.wants_snow_frames(&term));
}
