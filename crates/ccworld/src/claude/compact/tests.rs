//! Tests for `compact`, each inside its own `TempDir`.

use super::*;
use crate::testutil::TempDir;
use std::os::unix::fs::symlink;

fn v(text: &str) -> Value {
    parse(text).unwrap()
}

fn point(model: Option<&str>, settings: &[Value], window: Option<u64>) -> Option<u64> {
    compaction_point(&PointInputs {
        model,
        settings,
        catalog_window: window,
        calibrated: None,
    })
}

#[test]
fn calibration_wins_over_everything() {
    let off = [v(r#"{"autoCompactEnabled":false}"#)];
    let i = PointInputs {
        model: None,
        settings: &off,
        catalog_window: Some(1_000_000),
        calibrated: Some(960_000),
    };
    assert_eq!(compaction_point(&i), Some(960_000));
}

#[test]
fn defaults_follow_the_catalog_window() {
    assert_eq!(point(None, &[], Some(1_000_000)), Some(367_000));
    assert_eq!(point(None, &[], Some(200_000)), Some(167_000));
    assert_eq!(point(None, &[], None), Some(167_000));
}

#[test]
fn local_env_beats_user_model_settings_beats_global() {
    let user = v(
        r#"{"modelSettings":{"m":{"autoCompactWindow":300000}},"env":{"CLAUDE_CODE_AUTO_COMPACT_WINDOW":"100000"}}"#,
    );
    let local = v(r#"{"env":{"CLAUDE_CODE_AUTO_COMPACT_WINDOW":500000}}"#);
    assert_eq!(
        point(Some("m"), &[user.clone(), local], Some(1_000_000)),
        Some(467_000)
    );
    assert_eq!(point(Some("m"), &[user], Some(1_000_000)), Some(67_000));
    let models =
        v(r#"{"modelSettings":{"m":{"autoCompactWindow":300000}},"autoCompactWindow":250000}"#);
    assert_eq!(
        point(Some("m"), std::slice::from_ref(&models), Some(1_000_000)),
        Some(267_000)
    );
    assert_eq!(
        point(Some("other"), &[models], Some(1_000_000)),
        Some(217_000)
    );
}

#[test]
fn auto_means_default_and_big_windows_are_capped() {
    let auto = [v(r#"{"autoCompactWindow":"auto"}"#)];
    assert_eq!(point(None, &auto, Some(1_000_000)), Some(367_000));
    let huge = [v(r#"{"autoCompactWindow":900000}"#)];
    assert_eq!(point(None, &huge, Some(200_000)), Some(167_000));
}

#[test]
fn one_m_suffix_matches_either_spelling() {
    let s = [v(
        r#"{"modelSettings":{"opus":{"autoCompactWindow":300000}}}"#,
    )];
    assert_eq!(point(Some("opus[1m]"), &s, Some(1_000_000)), Some(267_000));
    let s = [v(
        r#"{"modelSettings":{"opus[1m]":{"autoCompactWindow":300000}}}"#,
    )];
    assert_eq!(point(Some("opus[1m]"), &s, Some(1_000_000)), Some(267_000));
}

#[test]
fn enabled_flag_takes_the_highest_boolean() {
    let off = v(r#"{"autoCompactEnabled":false}"#);
    let on = v(r#"{"autoCompactEnabled":true}"#);
    assert_eq!(
        point(None, &[off.clone(), on.clone()], Some(200_000)),
        Some(167_000)
    );
    assert_eq!(point(None, &[on, off.clone()], Some(200_000)), None);
    let junk = v(r#"{"autoCompactEnabled":"no"}"#);
    assert_eq!(point(None, &[off, junk], Some(200_000)), None);
}

#[test]
fn pct_override_scales_the_window() {
    let pct = |p: &str| {
        [v(&format!(
            r#"{{"env":{{"CLAUDE_AUTOCOMPACT_PCT_OVERRIDE":"{p}"}}}}"#
        ))]
    };
    assert_eq!(point(None, &pct("1"), Some(200_000)), Some(2_000));
    assert_eq!(point(None, &pct("100"), Some(200_000)), Some(200_000));
    assert_eq!(point(None, &pct("0"), Some(200_000)), Some(167_000));
    assert_eq!(point(None, &pct("101"), Some(200_000)), Some(167_000));
    assert_eq!(point(None, &pct("80"), Some(1_000_000)), Some(800_000));
    let explicit = [v(
        r#"{"autoCompactWindow":400000,"env":{"CLAUDE_AUTOCOMPACT_PCT_OVERRIDE":80}}"#,
    )];
    assert_eq!(point(None, &explicit, Some(1_000_000)), Some(320_000));
}

#[test]
fn tiny_window_still_gives_a_point() {
    let s = [v(r#"{"autoCompactWindow":1000}"#)];
    assert_eq!(point(None, &s, Some(200_000)), Some(1));
}

#[test]
fn paths_are_user_project_local() {
    let p = settings_paths(Path::new("/c"), Path::new("/w"));
    assert_eq!(p[0], Path::new("/c/settings.json"));
    assert_eq!(p[1], Path::new("/w/.claude/settings.json"));
    assert_eq!(p[2], Path::new("/w/.claude/settings.local.json"));
}

#[test]
fn parse_settings_takes_objects_only() {
    assert!(parse_settings(r#"{"a":1}"#).is_some());
    assert!(parse_settings("[1]").is_none());
    assert!(parse_settings("{").is_none());
}

#[test]
fn read_settings_refuses_devices_and_big_files() {
    let dir = TempDir::new("settings");
    let ok = dir.write("ok.json", r#"{"a":1}"#);
    assert!(read_settings(&ok).is_some());
    assert!(read_settings(&dir.path().join("missing")).is_none());
    let zero = dir.path().join("zero.json");
    symlink("/dev/zero", &zero).unwrap();
    assert!(read_settings(&zero).is_none());
    assert_eq!(MAX_FILE, 1_048_576);
    let edge = dir.write("edge.json", &format!("{{}}{}", " ".repeat(1_048_574)));
    assert_eq!(fs::metadata(&edge).unwrap().len(), 1_048_576);
    assert!(read_settings(&edge).is_some());
    let big = dir.write("big.json", &format!("{{}}{}", " ".repeat(1_048_575)));
    assert!(read_settings(&big).is_none());
}

fn catalog(models: &str) -> String {
    format!(r#"{{"catalog":{{"config":{{"models":[{models}]}}}}}}"#)
}

#[test]
fn catalog_window_finds_exact_then_longest_prefix() {
    let dir = TempDir::new("catalog");
    dir.write(
        "a.json",
        &catalog(
            r#"{"id":"claude-x","runtime":{"max_input_tokens":200000}},{"id":"noid"},{"id":"bad","runtime":{}}"#,
        ),
    );
    dir.write(
        "b.json",
        &catalog(r#"{"id":"claude-x-big","runtime":{"max_input_tokens":1000000}}"#),
    );
    dir.write("broken.json", "{");
    dir.write("note.txt", "x");
    let d = dir.path();
    assert_eq!(catalog_window(d, "claude-x"), Some(200_000));
    assert_eq!(catalog_window(d, "claude-x-big"), Some(1_000_000));
    assert_eq!(catalog_window(d, "claude-x-big-2025"), Some(1_000_000));
    assert_eq!(catalog_window(d, "claude-x-2025"), Some(200_000));
    assert_eq!(catalog_window(d, "other"), None);
    assert_eq!(catalog_window(d, "bad"), None);
    assert_eq!(catalog_window(&d.join("missing"), "claude-x"), None);
}

#[test]
fn zero_windows_and_zero_calibration_are_ignored() {
    let file = [v(r#"{"autoCompactWindow":0}"#)];
    assert_eq!(point(None, &file, Some(200_000)), Some(167_000));
    let env = [v(r#"{"env":{"CLAUDE_CODE_AUTO_COMPACT_WINDOW":"0"}}"#)];
    assert_eq!(point(None, &env, Some(200_000)), Some(167_000));
    let i = PointInputs {
        model: None,
        settings: &[],
        catalog_window: Some(200_000),
        calibrated: Some(0),
    };
    assert_eq!(compaction_point(&i), Some(167_000));
}

#[test]
fn huge_windows_are_clamped_and_never_overflow() {
    let s = [v(
        r#"{"autoCompactWindow":18446744073709551615,"env":{"CLAUDE_AUTOCOMPACT_PCT_OVERRIDE":100}}"#,
    )];
    assert_eq!(point(None, &s, Some(u64::MAX)), Some(10_000_000));
    assert_eq!(point(None, &[], Some(u64::MAX)), Some(367_000));
}

#[test]
fn one_m_model_has_a_million_window_whatever_the_catalog_says() {
    let dir = TempDir::new("onem");
    dir.write(
        "a.json",
        &catalog(r#"{"id":"claude-opus-4-6","runtime":{"max_input_tokens":200000}}"#),
    );
    let d = dir.path();
    assert_eq!(catalog_window(d, "claude-opus-4-6[1m]"), Some(1_000_000));
    assert_eq!(catalog_window(d, "claude-opus-4-6"), Some(200_000));
    assert_eq!(catalog_window(d, "unknown[1m]"), Some(1_000_000));
}

#[test]
fn catalog_windows_are_clamped() {
    let dir = TempDir::new("clamp");
    dir.write(
        "a.json",
        &catalog(r#"{"id":"m","runtime":{"max_input_tokens":99999999999}}"#),
    );
    assert_eq!(catalog_window(dir.path(), "m"), Some(10_000_000));
}
