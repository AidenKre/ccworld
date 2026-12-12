//! The clock setting: read from the file, written back, and its default.

use super::*;

fn hours_in(dir: &TempDir, json: &str) -> Hours {
    PrefsFile::load(dir.write("s.json", json)).prefs().hours
}

#[test]
fn the_default_is_24_hour() {
    assert_eq!(Prefs::default().hours, Hours::TwentyFour);
    let dir = TempDir::new("prefs");
    assert_eq!(
        PrefsFile::load(dir.path().join("none.json")).prefs().hours,
        Hours::TwentyFour
    );
}

#[test]
fn a_good_word_is_read() {
    let dir = TempDir::new("prefs");
    assert_eq!(hours_in(&dir, r#"{"clock":"12h"}"#), Hours::Twelve);
    assert_eq!(hours_in(&dir, r#"{"clock":"24h"}"#), Hours::TwentyFour);
}

#[test]
fn a_missing_or_bad_word_is_24_hour() {
    let dir = TempDir::new("prefs");
    for json in [
        "{}",
        r#"{"clock":"12"}"#,
        r#"{"clock":"12H"}"#,
        r#"{"clock":12}"#,
        r#"{"clock":true}"#,
        r#"{"clock":null}"#,
        "not json",
    ] {
        assert_eq!(hours_in(&dir, json), Hours::TwentyFour, "{json}");
    }
}

#[test]
fn a_changed_clock_is_written_and_read_back() {
    let dir = TempDir::new("prefs");
    let path = dir.write("s.json", r#"{"zz":1}"#);
    let mut f = PrefsFile::load(path.clone());
    let p = Prefs {
        hours: Hours::Twelve,
        ..f.prefs()
    };
    f.set(&p, uid(&dir)).unwrap();
    let root = parse(&crate::testutil::read(&path).unwrap()).unwrap();
    assert_eq!(root.get("clock").and_then(Value::as_str), Some("12h"));
    assert_eq!(root.get("zz").and_then(Value::as_u64), Some(1));
    assert_eq!(PrefsFile::load(path.clone()).prefs().hours, Hours::Twelve);
    let back = Prefs {
        hours: Hours::TwentyFour,
        ..f.prefs()
    };
    f.set(&back, uid(&dir)).unwrap();
    assert_eq!(PrefsFile::load(path).prefs().hours, Hours::TwentyFour);
}

#[test]
fn an_unchanged_clock_is_not_written_over_a_bad_value() {
    let dir = TempDir::new("prefs");
    let path = dir.write("s.json", r#"{"clock":"noon"}"#);
    let mut f = PrefsFile::load(path.clone());
    let p = Prefs {
        notifications: false,
        ..f.prefs()
    };
    f.set(&p, uid(&dir)).unwrap();
    let root = parse(&crate::testutil::read(&path).unwrap()).unwrap();
    assert_eq!(root.get("clock").and_then(Value::as_str), Some("noon"));
    assert_eq!(f.prefs().hours, Hours::TwentyFour);
}

#[test]
fn an_unsaved_clock_stays_as_chosen() {
    let seen = Prefs::default();
    let chosen = Prefs {
        hours: Hours::Twelve,
        ..Prefs::default()
    };
    let now = Prefs {
        notifications: false,
        ..Prefs::default()
    };
    let kept = now.clone().with_unsaved(&seen, &chosen);
    assert_eq!(kept.hours, Hours::Twelve);
    assert!(!kept.notifications);
    let untouched = Prefs {
        hours: Hours::Twelve,
        ..Prefs::default()
    };
    assert_eq!(untouched.with_unsaved(&seen, &seen).hours, Hours::Twelve);
}
