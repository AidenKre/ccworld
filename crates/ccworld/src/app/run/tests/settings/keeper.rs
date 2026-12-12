//! The keeper's profile in the running app: hand edits, and saves that fail.

use std::fs;
use std::os::unix::fs::MetadataExt;

use super::*;
use crate::claude::settings_gen::Profile;
use crate::clock::Hours;

#[test]
fn a_save_keeps_a_keeper_hand_edit_not_yet_picked_up_and_then_shows_it() {
    let r = rig("set-keeper-edit");
    r.hooks();
    r.dir
        .write("state/settings.json", r#"{"keeper": {"safety": false}}"#);
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.uid = fs::metadata(&r.paths.state_dir).unwrap().uid();
    press(&mut app, &mut term, &[Key::Char('s')], START);
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(last(&term).contains("safety off: "));
    r.dir
        .write("state/settings.json", r#"{"keeper": {"safety": true}}"#);
    // The sea ice row changes before the five-second look at the file.
    press(&mut app, &mut term, &[Key::Char('l')], START + 200);
    app.tick(&mut src, &mut term, START + 200).unwrap();
    assert!(app.prefs().keeper.safety);
    assert!(PrefsFile::load(settings_path(&r)).prefs().keeper.safety);
    assert!(!last(&term).contains("safety off: "));
}

#[test]
fn a_hand_edit_of_the_keeper_is_picked_up_and_shown() {
    let r = rig("set-keeper-reload");
    r.hooks();
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    press(&mut app, &mut term, &[Key::Char('s')], START);
    app.tick(&mut src, &mut term, START).unwrap();
    r.dir.write(
        "state/settings.json",
        r#"{"keeper": {"model": "opus", "safety": false}}"#,
    );
    app.tick(&mut src, &mut term, START + 5_000).unwrap();
    assert_eq!(app.prefs().keeper.model, "opus");
    let shown = last(&term);
    assert!(shown.contains("safety off: "), "{shown}");
    assert!(shown.contains("model           opus"), "{shown}");
}

/// The settings screen open over a file holding `body`, with every save failing because the
/// app takes the settings directory to be another user's. Setting `app.uid` to the returned
/// id lets saves work.
fn open_unwritable(name: &str, body: &str) -> (Rig, App, Sources, Term, u32) {
    let r = rig(name);
    r.hooks();
    r.dir.write("state/settings.json", body);
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    let uid = fs::metadata(&r.paths.state_dir).unwrap().uid();
    app.uid = uid + 1;
    press(&mut app, &mut term, &[Key::Char('s')], START);
    app.tick(&mut src, &mut term, START).unwrap();
    (r, app, src, term, uid)
}

/// What a fresh start would read from the file.
fn on_disk(r: &Rig) -> Prefs {
    PrefsFile::load(settings_path(r)).prefs()
}

#[test]
fn a_save_after_a_failed_one_does_not_turn_safety_back_off() {
    let (r, mut app, mut src, mut term, uid) =
        open_unwritable("set-keeper-fail", r#"{"keeper":{"safety":false}}"#);
    r.dir
        .write("state/settings.json", r#"{"keeper":{"safety":true}}"#);
    press(&mut app, &mut term, &[Key::Char('l')], START + 200);
    assert!(app.flash(START + 200).is_some());
    app.tick(&mut src, &mut term, START + 200).unwrap();
    assert!(app.prefs().keeper.safety);
    assert!(!last(&term).contains("safety off: "));
    app.uid = uid;
    press(&mut app, &mut term, &[Key::Char('l')], START + 400);
    assert_eq!(on_disk(&r).sea_ice, SeaIce::SevenDay);
    assert!(on_disk(&r).keeper.safety);
}

#[test]
fn a_save_over_a_half_saved_file_leaves_what_the_fixed_file_holds() {
    let (r, mut app, _src, mut term, uid) = open_unwritable(
        "set-keeper-half",
        r#"{"keeper":{"dir":"/srv/old","model":"old","name":"old","args":["--verbose"],"safety":false},"notifications":false}"#,
    );
    app.uid = uid;
    r.dir.write("state/settings.json", r#"{"keeper":{"#);
    press(&mut app, &mut term, &[Key::Char('l')], START + 200);
    assert!(app.flash(START + 200).is_some());
    assert_eq!(app.prefs().sea_ice, SeaIce::FiveHour);
    let fixed = r#"{"keeper":{"dir":"/srv/new","model":"new","name":"new","args":[],"safety":true},"notifications":true}"#;
    r.dir.write("state/settings.json", fixed);
    press(&mut app, &mut term, &[Key::Char('l')], START + 400);
    let want = Prefs {
        sea_ice: SeaIce::SevenDay,
        ice_start: 75,
        notifications: true,
        hours: Hours::TwentyFour,
        snow: crate::world::snowfall::Snow::Normal,
        keeper: Profile {
            model: "new".to_string(),
            name: "new".to_string(),
            ..Profile::new("/srv/new")
        },
    };
    assert_eq!(on_disk(&r), want);
    assert_eq!(app.prefs(), want);
}

#[test]
fn a_safety_switch_that_cannot_be_saved_leaves_the_screen_as_the_launch_reads_it() {
    let (r, mut app, mut src, mut term, _) =
        open_unwritable("set-keeper-stays", r#"{"keeper":{"safety":false}}"#);
    press(
        &mut app,
        &mut term,
        &[Key::Char('k'), Key::Char('l')],
        START + 200,
    );
    let flash = app.flash(START + 200).unwrap_or_default();
    assert!(flash.starts_with("could not save settings: "), "{flash}");
    app.tick(&mut src, &mut term, START + 200).unwrap();
    assert!(!app.prefs_file.keeper(&Profile::new("/srv/agent")).safety);
    assert!(!app.prefs().keeper.safety);
    assert!(last(&term).contains("safety off: "));
    assert!(!on_disk(&r).keeper.safety);
    assert_eq!(on_disk(&r).sea_ice, SeaIce::Auto);
}

#[test]
fn a_choice_that_could_not_be_saved_stays_and_goes_with_the_next_save() {
    let (r, mut app, _src, mut term, uid) = open_unwritable("set-keeper-retry", "{}");
    r.dir.write("state/settings.json", r#"{"sea_ice":"7d"}"#);
    press(
        &mut app,
        &mut term,
        &[Key::Char('j'), Key::Char('j'), Key::Char('l')],
        START + 200,
    );
    assert!(!app.prefs().notifications);
    assert_eq!(app.prefs().sea_ice, SeaIce::SevenDay);
    app.uid = uid;
    press(
        &mut app,
        &mut term,
        &[
            Key::Char('j'),
            Key::Char('j'),
            Key::Char('j'),
            Key::Char('l'),
        ],
        START + 400,
    );
    let mut want = Prefs {
        sea_ice: SeaIce::SevenDay,
        notifications: false,
        ..Prefs::default()
    };
    want.keeper.safety = false;
    assert_eq!(on_disk(&r), want);
}
