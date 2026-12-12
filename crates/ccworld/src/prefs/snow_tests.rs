//! The snow setting: read from the file, written back, and its default.

use super::*;
use crate::testutil::TempDir;
use std::os::unix::fs::MetadataExt;

fn uid(dir: &TempDir) -> u32 {
    fs::metadata(dir.path()).unwrap().uid()
}

fn snow_in(dir: &TempDir, json: &str) -> Snow {
    PrefsFile::load(dir.write("s.json", json)).prefs().snow
}

#[test]
fn the_default_is_normal() {
    assert_eq!(Prefs::default().snow, Snow::Normal);
    let dir = TempDir::new("prefs-snow");
    assert_eq!(
        PrefsFile::load(dir.path().join("none.json")).prefs().snow,
        Snow::Normal
    );
}

#[test]
fn each_good_word_is_read() {
    let dir = TempDir::new("prefs-snow");
    for (word, want) in [
        ("off", Snow::Off),
        ("light", Snow::Light),
        ("normal", Snow::Normal),
        ("heavy", Snow::Heavy),
        ("extra", Snow::ExtraHeavy),
    ] {
        let json = format!(r#"{{"snow":"{word}"}}"#);
        assert_eq!(snow_in(&dir, &json), want, "{word}");
    }
}

#[test]
fn a_missing_key_a_wrong_type_or_an_unknown_word_is_normal() {
    let dir = TempDir::new("prefs-snow");
    for json in [
        "{}",
        r#"{"snow":"medium"}"#,
        r#"{"snow":"extra heavy"}"#,
        r#"{"snow":"Heavy"}"#,
        r#"{"snow":""}"#,
        r#"{"snow":3}"#,
        r#"{"snow":true}"#,
        r#"{"snow":null}"#,
        r#"{"snow":["off"]}"#,
        "not json",
    ] {
        assert_eq!(snow_in(&dir, json), Snow::Normal, "{json}");
    }
}

#[test]
fn a_changed_snow_is_written_and_read_back_beside_the_other_keys() {
    let dir = TempDir::new("prefs-snow");
    let path = dir.write("s.json", r#"{"zz":1,"clock":"12h"}"#);
    let mut f = PrefsFile::load(path.clone());
    for snow in [Snow::ExtraHeavy, Snow::Off, Snow::Normal] {
        let p = Prefs { snow, ..f.prefs() };
        f.set(&p, uid(&dir)).unwrap();
        let root = parse(&crate::testutil::read(&path).unwrap()).unwrap();
        assert_eq!(root.get("snow").and_then(Value::as_str), Some(snow.word()));
        assert_eq!(root.get("zz").and_then(Value::as_u64), Some(1));
        assert_eq!(root.get("clock").and_then(Value::as_str), Some("12h"));
        assert_eq!(PrefsFile::load(path.clone()).prefs().snow, snow);
    }
}

#[test]
fn a_snow_that_did_not_change_writes_nothing() {
    let dir = TempDir::new("prefs-snow");
    let path = dir.path().join("s.json");
    let mut f = PrefsFile::load(path.clone());
    let p = Prefs {
        notifications: false,
        ..f.prefs()
    };
    f.set(&p, uid(&dir)).unwrap();
    let root = parse(&crate::testutil::read(&path).unwrap()).unwrap();
    assert!(root.get("snow").is_none(), "{root:?}");
    assert_eq!(root.get("notifications"), Some(&Value::Bool(false)));
}

#[test]
fn an_unchanged_snow_is_not_written_over_a_bad_value() {
    let dir = TempDir::new("prefs-snow");
    let path = dir.write("s.json", r#"{"snow":"blizzard"}"#);
    let mut f = PrefsFile::load(path.clone());
    let p = Prefs {
        notifications: false,
        ..f.prefs()
    };
    f.set(&p, uid(&dir)).unwrap();
    let root = parse(&crate::testutil::read(&path).unwrap()).unwrap();
    assert_eq!(root.get("snow").and_then(Value::as_str), Some("blizzard"));
    assert_eq!(f.prefs().snow, Snow::Normal);
}

#[test]
fn a_snow_chosen_over_a_hand_edit_is_written_and_the_edit_to_other_keys_stays() {
    let dir = TempDir::new("prefs-snow");
    let path = dir.write("s.json", "{}");
    let mut f = PrefsFile::load(path.clone());
    let chosen = Prefs {
        snow: Snow::Heavy,
        ..f.prefs()
    };
    dir.write("s.json", r#"{"zz":2}"#);
    f.set(&chosen, uid(&dir)).unwrap();
    let root = parse(&crate::testutil::read(&path).unwrap()).unwrap();
    assert_eq!(root.get("snow").and_then(Value::as_str), Some("heavy"));
    assert_eq!(root.get("zz").and_then(Value::as_u64), Some(2));
}

#[test]
fn an_unsaved_snow_stays_as_chosen() {
    let seen = Prefs::default();
    let chosen = Prefs {
        snow: Snow::Light,
        ..Prefs::default()
    };
    let now = Prefs {
        notifications: false,
        ..Prefs::default()
    };
    let kept = now.clone().with_unsaved(&seen, &chosen);
    assert_eq!(kept.snow, Snow::Light);
    assert!(!kept.notifications);
    // A choice that left the snow as it was does not undo a hand edit of it.
    let edited = Prefs {
        snow: Snow::Heavy,
        ..Prefs::default()
    };
    assert_eq!(edited.with_unsaved(&seen, &seen).snow, Snow::Heavy);
}
