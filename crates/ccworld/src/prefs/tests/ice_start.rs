//! Where the sea ice starts: read from the file, written back, and its default.

use super::*;

fn start_in(dir: &TempDir, json: &str) -> u8 {
    PrefsFile::load(dir.write("s.json", json)).prefs().ice_start
}

#[test]
fn the_default_start_is_75() {
    assert_eq!(ICE_START_DEFAULT, 75);
    assert_eq!(Prefs::default().ice_start, 75);
    let dir = TempDir::new("prefs");
    assert_eq!(
        PrefsFile::load(dir.path().join("none.json"))
            .prefs()
            .ice_start,
        75
    );
}

#[test]
fn a_good_start_is_read() {
    let dir = TempDir::new("prefs");
    for n in [0, 1, 50, 77, 98, 99] {
        assert_eq!(start_in(&dir, &format!("{{\"ice_start\":{n}}}")), n);
    }
    assert_eq!(start_in(&dir, r#"{"ice_start":80.0}"#), 80);
}

#[test]
fn a_missing_or_bad_start_is_75() {
    let dir = TempDir::new("prefs");
    for json in [
        "{}",
        r#"{"ice_start":100}"#,
        r#"{"ice_start":256}"#,
        r#"{"ice_start":335}"#,
        r#"{"ice_start":-5}"#,
        r#"{"ice_start":12.5}"#,
        r#"{"ice_start":"50"}"#,
        r#"{"ice_start":null}"#,
        r#"{"ice_start":true}"#,
    ] {
        assert_eq!(start_in(&dir, json), 75, "{json}");
    }
    assert_eq!(start_in(&dir, "not json"), 75);
}

#[test]
fn a_changed_start_is_written_and_read_back() {
    let dir = TempDir::new("prefs");
    let path = dir.write("s.json", r#"{"zz":1}"#);
    let mut f = PrefsFile::load(path.clone());
    let p = Prefs {
        ice_start: 40,
        ..f.prefs()
    };
    f.set(&p, uid(&dir)).unwrap();
    let root = parse(&crate::testutil::read(&path).unwrap()).unwrap();
    assert_eq!(root.get("ice_start").and_then(Value::as_u64), Some(40));
    assert_eq!(root.get("zz").and_then(Value::as_u64), Some(1));
    assert_eq!(PrefsFile::load(path).prefs().ice_start, 40);
}

#[test]
fn an_unchanged_start_is_not_written_over_a_bad_value() {
    let dir = TempDir::new("prefs");
    let path = dir.write("s.json", r#"{"ice_start":"lots"}"#);
    let mut f = PrefsFile::load(path.clone());
    let p = Prefs {
        notifications: false,
        ..f.prefs()
    };
    f.set(&p, uid(&dir)).unwrap();
    let root = parse(&crate::testutil::read(&path).unwrap()).unwrap();
    assert_eq!(root.get("ice_start").and_then(Value::as_str), Some("lots"));
    assert_eq!(f.prefs().ice_start, 75);
}

#[test]
fn an_unsaved_start_stays_as_chosen() {
    let seen = Prefs::default();
    let chosen = Prefs {
        ice_start: 90,
        ..Prefs::default()
    };
    let now = Prefs {
        notifications: false,
        ..Prefs::default()
    };
    let kept = now.clone().with_unsaved(&seen, &chosen);
    assert_eq!(kept.ice_start, 90);
    assert!(!kept.notifications);
    let untouched = Prefs {
        ice_start: 10,
        ..Prefs::default()
    };
    assert_eq!(untouched.with_unsaved(&seen, &seen).ice_start, 10);
}
