//! Tests for `slow`, each inside its own `TempDir`.

use super::*;
use crate::claude::settings::install;
use crate::claude::statusline_input::StatuslineSnapshot;
use crate::statusline::encode_snapshot;
use crate::testutil::TempDir;
use std::fs::File;
use std::os::unix::fs::MetadataExt;
use std::time::{Duration, UNIX_EPOCH};

const NOW: u64 = 1_700_000_000_000;

fn slow(dir: &TempDir) -> Slow {
    let home = dir.path().to_path_buf();
    let uid = fs::metadata(&home).unwrap().uid();
    Slow::new(
        Paths {
            claude_dir: home.join(".claude"),
            state_dir: home.join("state"),
            config_dir: home.join("config"),
            home,
        },
        uid,
    )
}

/// The sessions directory Claude Code keeps, empty: no session is live.
fn sessions_dir(dir: &TempDir) {
    fs::create_dir_all(dir.path().join(".claude/sessions")).unwrap();
}

fn touch(path: &Path, ms: u64) {
    File::open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_millis(ms))
        .unwrap();
}

fn snap(id: &str, ts: u64, five_resets_s: u64) -> String {
    encode_snapshot(&StatuslineSnapshot {
        session_id: id.to_string(),
        ts_ms: ts,
        usage: Usage {
            five_hour: Some(UsageWindow {
                used_pct: 40,
                resets_at_s: five_resets_s,
            }),
            seven_day: None,
        },
    })
}

fn q<'a>(id: &'a str, cwd: &'a Path) -> PointQuery<'a> {
    PointQuery {
        id,
        cwd,
        model: None,
        calibrated: None,
    }
}

#[test]
fn newest_usage_wins_and_stale_windows_go() {
    let dir = TempDir::new("usage");
    let mut s = slow(&dir);
    assert_eq!(s.usage(NOW), None);
    dir.write("state/statusline/a.json", &snap("a", 10, NOW / 1000 + 100));
    dir.write("state/statusline/b.json", &snap("b", 20, NOW / 1000 + 200));
    let got = s.usage(NOW).unwrap().five_hour.unwrap();
    assert_eq!(got.resets_at_s, NOW / 1000 + 200);
    assert_eq!(s.usage(NOW + 200_000), None);
    assert_eq!(
        s.usage(NOW + 199_999).unwrap().five_hour.unwrap().used_pct,
        40
    );
}

#[test]
fn a_window_one_second_past_is_dropped_and_one_ahead_kept() {
    let dir = TempDir::new("window");
    let mut s = slow(&dir);
    dir.write("state/statusline/a.json", &snap("a", 1, 1000));
    assert!(s.usage(1_001_000).is_none());
    assert!(s.usage(999_000).is_some());
}

#[test]
fn hooks_flag_follows_the_file_and_is_cached() {
    let dir = TempDir::new("hooks");
    let mut s = slow(&dir);
    assert!(!s.hooks_installed());
    assert_eq!(s.parses(), 0);
    let text = install(&ccworld_json::parse("{}").unwrap(), "/opt/ccworld", false)
        .value
        .to_pretty();
    let path = dir.write(".claude/settings.json", &text);
    assert!(s.hooks_installed());
    assert_eq!(s.parses(), 1);
    assert!(s.hooks_installed());
    assert_eq!(s.parses(), 1);
    touch(&path, 5_000);
    assert!(s.hooks_installed());
    assert_eq!(s.parses(), 2);
    dir.write(".claude/settings.json", "{}");
    assert!(!s.hooks_installed());
    assert_eq!(s.parses(), 3);
}

#[test]
fn point_follows_settings_and_is_cached() {
    let dir = TempDir::new("points");
    let mut s = slow(&dir);
    let cwd = dir.path().join("srv/proj");
    let local = dir.write(
        "srv/proj/.claude/settings.local.json",
        "{\"autoCompactWindow\":100000}",
    );
    let want = |n: u64| BTreeMap::from([("s1".to_string(), n)]);
    assert_eq!(s.points(&[q("s1", &cwd)], NOW), want(67_000));
    assert_eq!(s.parses(), 1);
    assert_eq!(s.points(&[q("s1", &cwd)], NOW + 1), want(67_000));
    assert_eq!(s.parses(), 1);
    dir.write(
        "srv/proj/.claude/settings.local.json",
        "{\"autoCompactWindow\":150000}",
    );
    touch(&local, 9_000);
    assert_eq!(s.points(&[q("s1", &cwd)], NOW + 2), want(117_000));
    assert_eq!(s.parses(), 2);
    let calibrated = PointQuery {
        calibrated: Some(321),
        ..q("s1", &cwd)
    };
    assert_eq!(s.points(&[calibrated], NOW + 3), want(321));
    assert_eq!(s.parses(), 2);
}

#[test]
fn removed_settings_file_and_departed_sessions_are_forgotten() {
    let dir = TempDir::new("forget");
    let mut s = slow(&dir);
    let cwd = dir.path().join("srv/p");
    let file = dir.write(
        "srv/p/.claude/settings.json",
        "{\"autoCompactWindow\":100000}",
    );
    assert_eq!(s.points(&[q("a", &cwd)], NOW).get("a"), Some(&67_000));
    std::fs::remove_file(file).unwrap();
    assert_eq!(s.points(&[q("a", &cwd)], NOW).get("a"), Some(&167_000));
    assert!(s.points(&[], NOW).is_empty());
    assert!(s.points.is_empty() && s.files.is_empty());
}

#[test]
fn auto_compact_off_gives_no_point() {
    let dir = TempDir::new("off");
    let mut s = slow(&dir);
    let cwd = dir.path().join("srv/p");
    dir.write(
        "srv/p/.claude/settings.json",
        "{\"autoCompactEnabled\":false}",
    );
    assert!(s.points(&[q("a", &cwd)], NOW).is_empty());
}

fn catalog(window: u64) -> String {
    format!(
        "{{\"catalog\":{{\"config\":{{\"models\":[{{\"id\":\"m-1\",\"runtime\":{{\"max_input_tokens\":{window}}}}}]}}}}}}"
    )
}

#[test]
fn catalog_window_is_cached_for_the_ttl() {
    let dir = TempDir::new("catalog");
    let mut s = slow(&dir);
    let cwd = dir.path().join("srv/p");
    let file = dir.write(".claude/cache/model-catalog/c.json", &catalog(200_000));
    let query = || PointQuery {
        model: Some("m-1"),
        ..q("a", &cwd)
    };
    assert_eq!(s.points(&[query()], NOW).get("a"), Some(&167_000));
    dir.write(".claude/cache/model-catalog/c.json", &catalog(1_000_000));
    touch(&file, 7_000);
    let at = NOW + CATALOG_TTL_MS;
    assert_eq!(s.points(&[query()], at - 1).get("a"), Some(&167_000));
    assert_eq!(s.points(&[query()], at).get("a"), Some(&367_000));
}

#[test]
fn prune_deletes_only_old_files_of_dead_sessions() {
    let dir = TempDir::new("prune");
    let mut s = slow(&dir);
    sessions_dir(&dir);
    let old = NOW - PRUNE_AGE_MS - 1;
    let edge = NOW - PRUNE_AGE_MS + 1;
    let mut paths = Vec::new();
    for (sub, id, ext, ms) in [
        ("events", "dead", "jsonl", old),
        ("statusline", "dead", "json", old),
        ("events", "young", "jsonl", edge),
        ("statusline", "young", "json", edge),
        ("events", "live", "jsonl", old),
        ("statusline", "live", "json", old),
    ] {
        let p = dir.write(&format!("state/{sub}/{id}.{ext}"), "x");
        touch(&p, ms);
        paths.push(p);
    }
    let keep = BTreeSet::from(["live".to_string()]);
    assert_eq!(s.prune(&keep, NOW), 2);
    let exists: Vec<bool> = paths.iter().map(|p| p.exists()).collect();
    assert_eq!(exists, [false, false, true, true, true, true]);
}

#[test]
fn successive_prunes_reach_old_files_behind_a_full_window_of_young_ones() {
    let dir = TempDir::new("prune-rot");
    let mut s = slow(&dir);
    sessions_dir(&dir);
    let names = PRUNE_ENTRIES as u64 + 10;
    // A clock at a whole turn of the names puts the first window on the young files alone.
    let at = NOW - NOW % names;
    for i in 0..PRUNE_ENTRIES {
        touch(&dir.write(&format!("state/events/a{i:04}.jsonl"), "x"), at);
    }
    let old: Vec<PathBuf> = (0..10)
        .map(|i| {
            let p = dir.write(&format!("state/events/b{i}.jsonl"), "x");
            touch(&p, at - PRUNE_AGE_MS - 1);
            p
        })
        .collect();
    assert_eq!(s.prune(&BTreeSet::new(), at), 0);
    assert_eq!(s.prune(&BTreeSet::new(), at + PRUNE_ENTRIES as u64), 10);
    assert!(old.iter().all(|p| !p.exists()));
}

#[test]
fn prune_deletes_nothing_while_the_sessions_directory_cannot_be_read() {
    let dir = TempDir::new("prune-nosess");
    let mut s = slow(&dir);
    let old = NOW - PRUNE_AGE_MS - 1;
    let files = [
        dir.write("state/events/dead.jsonl", "x"),
        dir.write("state/statusline/dead.json", "x"),
    ];
    for f in &files {
        touch(f, old);
    }
    assert_eq!(s.prune(&BTreeSet::new(), NOW), 0, "no sessions directory");
    let sessions = dir.write(".claude/sessions", "not a directory");
    assert_eq!(s.prune(&BTreeSet::new(), NOW), 0, "sessions is a file");
    assert!(files.iter().all(|f| f.exists()));
    fs::remove_file(&sessions).unwrap();
    sessions_dir(&dir);
    assert_eq!(s.prune(&BTreeSet::new(), NOW), 2);
}

#[test]
fn prune_leaves_a_linked_directory_alone_and_still_prunes_the_other() {
    let dir = TempDir::new("prune-link");
    let mut s = slow(&dir);
    sessions_dir(&dir);
    let old = NOW - PRUNE_AGE_MS - 1;
    let target = dir.write("elsewhere/dead.json", "x");
    let events = dir.write("state/events/dead.jsonl", "x");
    touch(&target, old);
    touch(&events, old);
    std::os::unix::fs::symlink(
        dir.path().join("elsewhere"),
        dir.path().join("state/statusline"),
    )
    .unwrap();
    assert_eq!(s.prune(&BTreeSet::new(), NOW), 1);
    assert!(target.exists(), "a file behind the link was deleted");
    assert!(!events.exists());
}

#[test]
fn prune_without_directories_deletes_nothing() {
    let dir = TempDir::new("noprune");
    sessions_dir(&dir);
    assert_eq!(slow(&dir).prune(&BTreeSet::new(), NOW), 0);
}

#[test]
fn prune_age_is_exactly_24_hours_in_literal_milliseconds() {
    assert_eq!(PRUNE_AGE_MS, 86_400_000);
    let dir = TempDir::new("literal");
    let mut s = slow(&dir);
    sessions_dir(&dir);
    let mut paths = Vec::new();
    for (id, age) in [
        ("old", 86_400_001),
        ("edge", 86_400_000),
        ("young", 86_399_999),
    ] {
        let p = dir.write(&format!("state/events/{id}.jsonl"), "x");
        touch(&p, NOW - age);
        paths.push(p);
    }
    assert_eq!(s.prune(&BTreeSet::new(), NOW), 1);
    let exists: Vec<bool> = paths.iter().map(|p| p.exists()).collect();
    assert_eq!(exists, [false, true, true]);
}

#[test]
fn unchanged_snapshot_directory_is_not_scanned_again() {
    let dir = TempDir::new("scans");
    let mut s = slow(&dir);
    assert_eq!(s.usage(NOW), None);
    assert_eq!(s.scans(), 0);
    let sdir = dir.path().join("state/statusline");
    dir.write("state/statusline/a.json", &snap("a", 10, NOW / 1000 + 100));
    touch(&sdir, 1_000);
    assert_eq!(s.usage(NOW).unwrap().five_hour.unwrap().used_pct, 40);
    assert_eq!(s.scans(), 1);
    assert!(s.usage(NOW + 1).is_some());
    assert_eq!(s.scans(), 1);
    // The cached usage is still judged against the clock.
    assert_eq!(s.usage(NOW + 100_000), None);
    assert_eq!(s.scans(), 1);
    dir.write("state/statusline/b.json", &snap("b", 20, NOW / 1000 + 900));
    touch(&sdir, 2_000);
    let got = s.usage(NOW).unwrap().five_hour.unwrap();
    assert_eq!(got.resets_at_s, NOW / 1000 + 900);
    assert_eq!(s.scans(), 2);
    assert_eq!(s.snapshot_reads(), 2, "a, then only the new b");
}

#[test]
fn hooks_of_a_renamed_binary_count_once_slow_knows_its_path() {
    let dir = TempDir::new("hooks-renamed");
    let text = install(&ccworld_json::parse("{}").unwrap(), "/opt/tools/ccw", false)
        .value
        .to_pretty();
    dir.write(".claude/settings.json", &text);
    assert!(!slow(&dir).hooks_installed());
    assert!(slow(&dir).with_exe("/opt/tools/ccw").hooks_installed());
    assert!(!slow(&dir).with_exe("/opt/other/ccw").hooks_installed());
}
