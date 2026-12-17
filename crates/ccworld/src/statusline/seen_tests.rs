//! Tests for the kept reads of the statusline directory: a scan that keeps what it read gives
//! what a scan that starts afresh gives, whatever happened to the files in between, and reads
//! only what changed.

use super::*;
use crate::testutil::TempDir;
use std::fs;
use std::path::Path;

fn snap(id: &str, ts: u64, five: Option<(u32, u64)>, seven: Option<(u32, u64)>) -> String {
    let window = |w: Option<(u32, u64)>| {
        w.map(|(used_pct, resets_at_s)| UsageWindow {
            used_pct,
            resets_at_s,
        })
    };
    encode_snapshot(&StatuslineSnapshot {
        session_id: id.to_string(),
        ts_ms: ts,
        usage: Usage {
            five_hour: window(five),
            seven_day: window(seven),
        },
    })
}

/// Replaces `name` in `dir` the way the statusline does: written aside, then renamed over.
fn put(dir: &Path, name: &str, text: &str) {
    let aside = dir.join(format!("{name}.tmp"));
    fs::write(&aside, text).unwrap();
    // A rename cannot replace a directory.
    fs::remove_dir(dir.join(name)).ok();
    fs::rename(aside, dir.join(name)).unwrap();
}

#[test]
fn a_scan_reads_only_the_files_that_changed_since_the_last() {
    let d = TempDir::new("seen-reads");
    let mut seen = Seen::default();
    for (name, id) in [("a.json", "a"), ("b.json", "b"), ("c.json", "c")] {
        put(d.path(), name, &snap(id, 1000, Some((10, 5000)), None));
    }
    let first = latest_usage_seen(d.path(), &mut seen);
    assert_eq!((first, seen.reads()), (latest_usage(d.path()), 3));
    for _ in 0..3 {
        assert_eq!(
            latest_usage_seen(d.path(), &mut seen),
            latest_usage(d.path())
        );
    }
    assert_eq!(seen.reads(), 3, "nothing changed: nothing read");
    put(d.path(), "b.json", &snap("b", 2000, Some((20, 5000)), None));
    assert_eq!(
        latest_usage_seen(d.path(), &mut seen)
            .unwrap()
            .0
            .five_hour
            .unwrap()
            .used_pct,
        20
    );
    assert_eq!(seen.reads(), 4);
    fs::remove_file(d.path().join("a.json")).unwrap();
    latest_usage_seen(d.path(), &mut seen);
    put(d.path(), "a.json", &snap("a", 3000, Some((30, 5000)), None));
    let now = latest_usage_seen(d.path(), &mut seen).unwrap();
    assert_eq!((now.0.five_hour.unwrap().used_pct, now.1), (30, 3000));
    assert_eq!(seen.reads(), 5, "a file that came back is read again");
}

#[test]
fn a_rewrite_of_the_same_length_is_noticed() {
    let d = TempDir::new("seen-same-length");
    let mut seen = Seen::default();
    put(d.path(), "a.json", &snap("a", 1000, Some((10, 5000)), None));
    let one = latest_usage_seen(d.path(), &mut seen).unwrap();
    put(d.path(), "a.json", &snap("a", 1000, Some((11, 5000)), None));
    let two = latest_usage_seen(d.path(), &mut seen).unwrap();
    assert_eq!(
        (
            one.0.five_hour.unwrap().used_pct,
            two.0.five_hour.unwrap().used_pct
        ),
        (10, 11)
    );
    fs::write(
        d.path().join("a.json"),
        snap("a", 1000, Some((12, 5000)), None),
    )
    .unwrap();
    let three = latest_usage_seen(d.path(), &mut seen).unwrap();
    assert_eq!(three.0.five_hour.unwrap().used_pct, 12, "in place too");
}

#[test]
fn kept_reads_give_what_a_fresh_scan_gives_after_every_change() {
    let d = TempDir::new("seen-walk");
    let mut seen = Seen::default();
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = |n: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % n
    };
    let mut found = 0;
    for step in 0..400 {
        let name = format!("s{}.json", next(6));
        let path = d.path().join(&name);
        match next(8) {
            0..=2 => {
                let id = format!("id{}", next(3));
                let ts = 1000 + next(5);
                let mut window = || {
                    let w = (u32::try_from(next(100)).unwrap(), 4000 + next(3));
                    (next(3) != 0).then_some(w)
                };
                let (hours, days) = (window(), window());
                let text = snap(&id, ts, hours, days);
                put(d.path(), &name, &text);
            }
            3 => {
                fs::remove_file(&path).ok();
            }
            4 => put(d.path(), &name, "not a snapshot"),
            5 => {
                fs::remove_file(&path).ok();
                fs::create_dir(&path).ok();
            }
            6 => {
                fs::remove_dir(&path).ok();
                fs::remove_file(&path).ok();
                let target = d.path().join(format!("t{}", next(2)));
                fs::write(&target, snap("link", 9000, Some((77, 9999)), None)).unwrap();
                std::os::unix::fs::symlink(&target, &path).unwrap();
            }
            _ => {
                fs::remove_dir(&path).ok();
                fs::remove_file(&path).ok();
                put(d.path(), "other.txt", "x");
            }
        }
        let want = latest_usage(d.path());
        found += usize::from(want.is_some());
        assert_eq!(latest_usage_seen(d.path(), &mut seen), want, "step {step}");
        assert_eq!(
            latest_usage_seen(d.path(), &mut seen),
            want,
            "step {step} again"
        );
    }
    assert!(found > 100, "the walk has snapshots to find: {found}");
}
