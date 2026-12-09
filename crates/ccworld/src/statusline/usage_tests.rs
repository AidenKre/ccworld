//! Tests for `usage_report`: the object `usage --json` prints, over hand-written snapshot
//! directories.

use super::*;
use crate::testutil::TempDir;

const DAY_MS: u64 = 24 * 60 * 60 * 1000;

fn win(pct: u32, at: u64) -> UsageWindow {
    UsageWindow {
        used_pct: pct,
        resets_at_s: at,
    }
}

fn snap(id: &str, ts: u64) -> StatuslineSnapshot {
    StatuslineSnapshot {
        session_id: id.to_string(),
        ts_ms: ts,
        usage: Usage {
            five_hour: Some(win(61, 1000)),
            seven_day: Some(win(5, 2000)),
        },
    }
}

#[test]
fn both_windows_and_the_age() {
    let d = TempDir::new("ur-both");
    d.write("a.json", &encode_snapshot(&snap("a", 1000)));
    assert_eq!(
        usage_report(d.path(), 4000),
        concat!(
            r#"{"five_hour":{"used_percentage":61,"resets_at":1000},"#,
            r#""seven_day":{"used_percentage":5,"resets_at":2000},"age_ms":3000}"#
        )
    );
}

#[test]
fn the_window_the_snapshot_lacks_is_left_out() {
    let d = TempDir::new("ur-part");
    let mut s = snap("a", 1000);
    s.usage.five_hour = None;
    d.write("a.json", &encode_snapshot(&s));
    assert_eq!(
        usage_report(d.path(), 1500),
        r#"{"seven_day":{"used_percentage":5,"resets_at":2000},"age_ms":500}"#
    );
    s.usage = Usage {
        five_hour: Some(win(0, 7)),
        seven_day: None,
    };
    d.write("a.json", &encode_snapshot(&s));
    assert_eq!(
        usage_report(d.path(), 1000),
        r#"{"five_hour":{"used_percentage":0,"resets_at":7},"age_ms":0}"#
    );
}

#[test]
fn nothing_usable_saved_is_an_empty_object() {
    let d = TempDir::new("ur-none");
    assert_eq!(usage_report(d.path(), 5), "{}");
    assert_eq!(usage_report(&d.path().join("missing"), 5), "{}");
    let mut empty = snap("a", 1000);
    empty.usage = Usage::default();
    d.write("a.json", &encode_snapshot(&empty));
    assert_eq!(usage_report(d.path(), 5000), "{}");
}

#[test]
fn a_day_old_snapshot_is_aged_and_the_age_never_goes_negative() {
    let d = TempDir::new("ur-age");
    d.write("a.json", &encode_snapshot(&snap("a", 1000)));
    let aged = usage_report(d.path(), 1000 + DAY_MS);
    assert!(aged.ends_with(&format!(r#""age_ms":{DAY_MS}}}"#)), "{aged}");
    // A clock set back after the snapshot was saved.
    assert!(usage_report(d.path(), 10).ends_with(r#""age_ms":0}"#));
}

#[test]
fn damaged_files_are_skipped_and_the_valid_one_still_answers() {
    let d = TempDir::new("ur-bad");
    d.write("junk.json", "{{{ not json");
    assert_eq!(usage_report(d.path(), 5), "{}");
    d.write("a.json", &encode_snapshot(&snap("a", 1000)));
    d.write("zz.json", "\u{0}\u{1}garbage");
    d.write("old.json", r#"{"v":2,"ts":9,"session":"o"}"#);
    assert_eq!(
        usage_report(d.path(), 1001),
        concat!(
            r#"{"five_hour":{"used_percentage":61,"resets_at":1000},"#,
            r#""seven_day":{"used_percentage":5,"resets_at":2000},"age_ms":1}"#
        )
    );
}

#[test]
fn nothing_in_the_directory_changes() {
    let d = TempDir::new("ur-readonly");
    d.write("a.json", &encode_snapshot(&snap("a", 1000)));
    d.write("junk.json", "garbage");
    let listing = || {
        let mut names: Vec<_> = fs::read_dir(d.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        names.sort();
        let stamp = fs::metadata(d.path()).unwrap().modified().unwrap();
        (names, stamp)
    };
    let before = listing();
    // Far past the day after which a write would delete the snapshot.
    usage_report(d.path(), 1000 + 10 * DAY_MS);
    assert_eq!(before, listing());
    let junk = sys::read_capped(&d.path().join("junk.json"), 1024);
    assert_eq!(junk.unwrap().as_deref(), Some("garbage"));
}
