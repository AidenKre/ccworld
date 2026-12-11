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

#[test]
fn the_seven_day_window_is_the_newest_saved_one_whatever_newer_snapshots_lack() {
    let d = TempDir::new("ur-seven");
    assert_eq!(latest_seven_day(d.path()), None);
    let mut five_only = snap("c", 3000);
    five_only.usage.seven_day = None;
    d.write("c.json", &encode_snapshot(&five_only));
    assert_eq!(latest_seven_day(d.path()), None);
    let mut older = snap("a", 1000);
    older.usage.seven_day = Some(win(9, 1500));
    d.write("a.json", &encode_snapshot(&older));
    d.write("b.json", &encode_snapshot(&snap("b", 2000)));
    assert_eq!(latest_seven_day(d.path()), Some(win(5, 2000)));
    assert_eq!(latest_usage(d.path()).map(|(_, ts)| ts), Some(3000));
}

/// A snapshot whose only window is the seven-day one.
fn seven_only(id: &str, ts: u64, pct: u32, at: u64) -> StatuslineSnapshot {
    let mut s = snap(id, ts);
    s.usage = Usage {
        five_hour: None,
        seven_day: Some(win(pct, at)),
    };
    s
}

#[test]
fn an_idle_sessions_newer_but_lower_reading_does_not_pull_the_usage_back() {
    // Every session reports the account's usage as of its own last reply. An idle session still
    // rewrites its snapshot on each refresh, so its file is the newest while its number is old.
    let d = TempDir::new("ur-idle");
    d.write("a.json", &encode_snapshot(&seven_only("a", 1000, 96, 2000)));
    d.write("b.json", &encode_snapshot(&seven_only("b", 2000, 86, 2000)));
    let (usage, ts) = latest_usage(d.path()).unwrap();
    assert_eq!(usage.seven_day, Some(win(96, 2000)));
    assert_eq!(ts, 1000);
    assert_eq!(latest_seven_day(d.path()), Some(win(96, 2000)));
    assert_eq!(
        usage_report(d.path(), 1500),
        r#"{"seven_day":{"used_percentage":96,"resets_at":2000},"age_ms":500}"#
    );
}

#[test]
fn a_real_drop_after_the_window_reset_is_shown() {
    // The window reset: its end moved on, so the lower number is the new window's.
    let d = TempDir::new("ur-reset");
    d.write("a.json", &encode_snapshot(&seven_only("a", 1000, 96, 2000)));
    d.write("b.json", &encode_snapshot(&seven_only("b", 2000, 3, 9000)));
    assert_eq!(latest_seven_day(d.path()), Some(win(3, 9000)));
    // A session still holding the old window, written later, does not bring it back.
    d.write("c.json", &encode_snapshot(&seven_only("c", 3000, 99, 2000)));
    assert_eq!(latest_seven_day(d.path()), Some(win(3, 9000)));
}

#[test]
fn each_window_keeps_its_own_highest_reading() {
    let d = TempDir::new("ur-each");
    let mut a = snap("a", 3000);
    a.usage.five_hour = Some(win(40, 1000));
    a.usage.seven_day = Some(win(50, 2000));
    let mut b = snap("b", 2000);
    b.usage.five_hour = Some(win(45, 1000));
    b.usage.seven_day = Some(win(48, 2000));
    d.write("a.json", &encode_snapshot(&a));
    d.write("b.json", &encode_snapshot(&b));
    let (usage, ts) = latest_usage(d.path()).unwrap();
    assert_eq!(usage.five_hour, Some(win(45, 1000)));
    assert_eq!(usage.seven_day, Some(win(50, 2000)));
    assert_eq!(ts, 2000);
}

#[test]
fn the_age_is_that_of_the_oldest_reading_kept() {
    let d = TempDir::new("ur-oldest");
    // The five-hour reading is the one from the first snapshot: the later one has an earlier reset.
    let mut first = snap("a", 1000);
    first.usage.seven_day = Some(win(5, 2000));
    let mut later = snap("b", 5000);
    later.usage.five_hour = Some(win(10, 500));
    later.usage.seven_day = Some(win(9, 2000));
    d.write("a.json", &encode_snapshot(&first));
    d.write("b.json", &encode_snapshot(&later));
    let (usage, ts) = latest_usage(d.path()).unwrap();
    assert_eq!(usage.five_hour, Some(win(61, 1000)));
    assert_eq!(usage.seven_day, Some(win(9, 2000)));
    assert_eq!(ts, 1000);
    assert!(usage_report(d.path(), 6000).ends_with(r#""age_ms":5000}"#));
}

#[test]
fn a_later_reset_is_fresher_even_at_a_lower_percentage() {
    let earlier_file_later_reset = (win(10, 3000), 1000);
    let later_file_earlier_reset = (win(90, 2000), 5000);
    assert!(fresher(
        &earlier_file_later_reset,
        &later_file_earlier_reset
    ));
    assert!(!fresher(
        &later_file_earlier_reset,
        &earlier_file_later_reset
    ));
}

#[test]
fn a_higher_percentage_is_fresher_within_one_reset_whatever_the_file() {
    let earlier_file_higher_pct = (win(95, 2000), 1000);
    let later_file_lower_pct = (win(90, 2000), 5000);
    assert!(fresher(&earlier_file_higher_pct, &later_file_lower_pct));
    assert!(!fresher(&later_file_lower_pct, &earlier_file_higher_pct));
}

#[test]
fn only_a_full_tie_is_dated_by_the_later_file_in_either_order() {
    let earlier = (win(90, 2000), 1000);
    let later = (win(90, 2000), 2000);
    assert!(fresher(&later, &earlier));
    assert!(!fresher(&earlier, &later));
}

#[test]
fn a_window_the_newest_snapshot_lacks_is_not_brought_back_by_an_older_one() {
    let d = TempDir::new("ur-lacks");
    d.write("a.json", &encode_snapshot(&snap("a", 1000)));
    d.write("b.json", &encode_snapshot(&seven_only("b", 2000, 4, 2000)));
    let (usage, _) = latest_usage(d.path()).unwrap();
    assert_eq!(usage.five_hour, None);
    assert_eq!(usage.seven_day, Some(win(5, 2000)));
}

#[test]
fn equal_readings_are_dated_by_the_later_snapshot() {
    let d = TempDir::new("ur-tie");
    d.write("a.json", &encode_snapshot(&seven_only("a", 1000, 90, 2000)));
    d.write("b.json", &encode_snapshot(&seven_only("b", 2000, 90, 2000)));
    assert_eq!(latest_usage(d.path()).map(|(_, ts)| ts), Some(2000));
}
