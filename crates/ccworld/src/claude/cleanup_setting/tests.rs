//! Tests for reading `cleanupPeriodDays`: absent, set, and every way the file can be unusable,
//! on files written by hand in a temporary directory.

use super::*;
use crate::testutil::TempDir;

fn read_text(name: &str, text: &str) -> Cleanup {
    let tmp = TempDir::new(name);
    let file = tmp.write("settings.json", text);
    read(&file)
}

#[test]
fn a_missing_file_or_a_file_without_the_setting_is_unset() {
    let tmp = TempDir::new("cleanup-missing");
    assert_eq!(read(&tmp.path().join("settings.json")), Cleanup::Unset);
    assert_eq!(read_text("cleanup-none", "{}"), Cleanup::Unset);
    assert_eq!(
        read_text(
            "cleanup-other",
            r#"{"model":"sonnet","cleanupPeriodDay":3}"#
        ),
        Cleanup::Unset
    );
}

#[test]
fn the_setting_is_read_as_whole_days() {
    let got = |value: &str| read_text("cleanup-days", &format!(r#"{{"{KEY}":{value}}}"#));
    assert_eq!(got("30"), Cleanup::Days(30));
    assert_eq!(got("90.0"), Cleanup::Days(90));
    assert_eq!(got("0"), Cleanup::Days(0));
    assert_eq!(got("-1"), Cleanup::Days(-1));
}

#[test]
fn a_value_of_another_kind_is_unreadable() {
    for value in ["\"30\"", "1.5", "null", "true", "[30]", "1e400"] {
        let got = read_text("cleanup-kind", &format!(r#"{{"{KEY}":{value}}}"#));
        assert_eq!(
            got,
            Cleanup::Unreadable("cleanupPeriodDays is not a whole number".to_owned()),
            "{value}"
        );
    }
}

#[test]
fn a_damaged_or_unusable_file_is_unreadable_and_names_no_path() {
    let damaged = read_text("cleanup-bad", "{not json");
    assert_eq!(
        damaged,
        Cleanup::Unreadable("it is not valid JSON".to_owned())
    );
    let tmp = TempDir::new("cleanup-dir");
    let dir = tmp.path().join("settings.json");
    std::fs::create_dir(&dir).unwrap();
    let Cleanup::Unreadable(reason) = read(&dir) else {
        panic!("a directory is not a settings file");
    };
    assert!(!reason.contains('/'), "{reason}");
    let big = read_text(
        "cleanup-big",
        &" ".repeat(usize::try_from(MAX_SETTINGS).unwrap() + 1),
    );
    assert!(matches!(big, Cleanup::Unreadable(_)), "{big:?}");
}

#[test]
fn reading_leaves_the_file_as_it_was() {
    let tmp = TempDir::new("cleanup-readonly");
    let text = r#"{"cleanupPeriodDays":7,"model":"x"}"#;
    let file = tmp.write("settings.json", text);
    let before = std::fs::metadata(&file).unwrap().modified().unwrap();
    assert_eq!(read(&file), Cleanup::Days(7));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    assert_eq!(
        std::fs::metadata(&file).unwrap().modified().unwrap(),
        before
    );
}
