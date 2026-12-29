//! A settings file that cannot be read while ccworld runs.

use std::cell::Cell as Count;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::rc::Rc;
use std::sync::mpsc::channel;

use ccworld_term::Outcome;

use super::*;

const GOOD: &str = r#"{"notifications": false, "clock": "12h", "keeper": {"model": "opus"}}"#;
const HALF: &str = r#"{"notifications": false, "clo"#;
const KEPT: &str = "settings.json cannot be read: using the last good settings";
const DEFAULTS: &str = "settings.json cannot be read: using the defaults";

fn write(r: &Rig, text: &str) {
    r.dir.write("state/settings.json", text);
}

/// An app over a settings file holding `text`, ticked once.
fn started(name: &str, text: &str) -> (Rig, App, Sources, Term) {
    let r = rig(name);
    r.hooks();
    write(&r, text);
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.tick(&mut src, &mut term, START).unwrap();
    (r, app, src, term)
}

#[test]
fn a_broken_edit_keeps_the_last_good_settings_until_the_file_is_fixed() {
    let (r, mut app, mut src, mut term) = started("set-broken", GOOD);
    let good = app.prefs();
    assert!(!last(&term).contains("cannot be read"));
    write(&r, HALF);
    app.tick(&mut src, &mut term, START + 5_000).unwrap();
    assert_eq!(app.prefs(), good);
    assert!(last(&term).contains(KEPT), "{}", last(&term));
    write(&r, r#"{"notifications": true}"#);
    app.tick(&mut src, &mut term, START + 10_000).unwrap();
    assert!(app.prefs().notifications);
    assert_eq!(app.prefs().hours.text(), "24h");
    assert!(!last(&term).contains("cannot be read"));
}

#[test]
fn a_file_broken_from_the_start_is_the_defaults_and_says_so() {
    let (r, mut app, mut src, mut term) = started("set-broken-start", HALF);
    assert_eq!(app.prefs(), Prefs::default());
    assert!(last(&term).contains(DEFAULTS), "{}", last(&term));
    write(&r, GOOD);
    app.tick(&mut src, &mut term, START + 5_000).unwrap();
    assert!(!app.prefs().notifications);
    assert!(!last(&term).contains("cannot be read"));
}

#[test]
fn a_deleted_file_is_the_defaults_and_no_notice() {
    let (r, mut app, mut src, mut term) = started("set-gone", GOOD);
    fs::remove_file(settings_path(&r)).unwrap();
    app.tick(&mut src, &mut term, START + 5_000).unwrap();
    assert!(app.prefs().notifications);
    assert!(!last(&term).contains("cannot be read"));
}

#[test]
fn the_keeper_is_not_opened_while_the_file_cannot_be_read() {
    let (r, app, mut src, mut term) = started("set-broken-keeper", GOOD);
    let starts = Rc::new(Count::new(0));
    let count = Rc::clone(&starts);
    let mut app = app.with_keeper(Box::new(move |_, _| {
        count.set(count.get() + 1);
        let (send, answer) = channel();
        send.send(Ok(Outcome::Opened)).ok();
        answer
    }));
    // Not yet picked up by the five-second look: Enter reads the file itself.
    write(&r, HALF);
    press(&mut app, &mut term, &[Key::Char('L'), Key::Enter], START);
    app.tick(&mut src, &mut term, START + 200).unwrap();
    assert_eq!(starts.get(), 0);
    let why = "keeper not opened: settings.json cannot be read";
    assert!(last(&term).contains(why), "{}", last(&term));
    write(&r, GOOD);
    press(&mut app, &mut term, &[Key::Enter], START + 400);
    assert_eq!(starts.get(), 1);
}

#[test]
fn a_change_on_the_screen_leaves_the_broken_file_as_it_is() {
    let (r, mut app, mut src, mut term) = started("set-broken-save", GOOD);
    app.uid = fs::metadata(&r.paths.state_dir).unwrap().uid();
    write(&r, HALF);
    press(
        &mut app,
        &mut term,
        &[Key::Char('s'), Key::Char('l')],
        START,
    );
    app.tick(&mut src, &mut term, START + 200).unwrap();
    let kept = crate::sys::read_capped(&settings_path(&r), 1024).unwrap();
    assert_eq!(kept.as_deref(), Some(HALF));
    let flash = app.flash(START + 200).unwrap_or_default();
    assert!(flash.starts_with("could not save settings: "), "{flash}");
    let chosen = app.prefs();
    assert_eq!(chosen.sea_ice, SeaIce::FiveHour);
    assert_eq!(chosen.hours.text(), "12h");
    // A further edit that is still broken changes nothing in force, the choice included.
    write(&r, "{");
    app.tick(&mut src, &mut term, START + 5_000).unwrap();
    assert_eq!(app.prefs(), chosen);
}
