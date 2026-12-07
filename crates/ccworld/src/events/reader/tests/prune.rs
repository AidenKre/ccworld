//! Tests for `prune_dir`.

use super::*;

/// No live sessions.
static NO_LIVE: BTreeSet<String> = BTreeSet::new();

/// A rule keeping `keep`, deleting past `age_ms`, touching at most `max` files.
fn rule(keep: &BTreeSet<String>, age_ms: u64, max: usize) -> PruneRule<'_> {
    PruneRule {
        keep,
        max_age_ms: age_ms,
        live: &NO_LIVE,
        live_max_age_ms: age_ms,
        max_entries: max,
    }
}

fn old_file(d: &TempDir, name: &str, ms: u64) -> PathBuf {
    let p = d.path().join(name);
    append(&p, "x\n");
    touch(&p, ms);
    p
}

#[test]
fn prune_removes_old_files_of_every_kind_and_keeps_the_rest() {
    let d = TempDir::new("pr");
    let day = 86_400_000;
    let old = NOW - day - 1;
    let gone = [
        "a.jsonl",
        "a.jsonl.1",
        "b.json",
        "b.json.123.4.tmp",
        "c.tmp",
    ]
    .map(|n| old_file(&d, n, old));
    let kept = [
        old_file(&d, "keep.jsonl", old),
        old_file(&d, "keep.jsonl.1", old),
        old_file(&d, "keep.json", old),
        old_file(&d, "keep.json.9.9.tmp", old),
        old_file(&d, "young.jsonl", NOW - day),
        old_file(&d, "future.json", NOW + day),
        old_file(&d, "notes.txt", old),
        old_file(&d, "bad id.jsonl", old),
        old_file(&d, ".tmp", old),
        old_file(&d, "README", old),
    ];
    fs::create_dir(d.path().join("sub.jsonl")).unwrap();
    std::os::unix::fs::symlink(&kept[6], d.path().join("link.jsonl")).unwrap();
    let keep = live(&["keep"]);
    let removed = prune_dir(d.path(), &rule(&keep, day, 256), NOW, 7).unwrap();
    assert_eq!(removed, gone.len());
    for p in &gone {
        assert!(!p.exists(), "{} should be gone", p.display());
    }
    for p in &kept {
        assert!(p.exists(), "{} should be kept", p.display());
    }
    assert!(d.path().join("sub.jsonl").is_dir());
    assert!(fs::symlink_metadata(d.path().join("link.jsonl")).is_ok());
}

#[test]
fn prune_looks_at_no_more_than_max_entries() {
    let d = TempDir::new("pr");
    for i in 0..300 {
        old_file(&d, &format!("s{i}.jsonl"), NOW - 10_000);
    }
    let none = live(&[]);
    let r = rule(&none, 1_000, 256);
    assert_eq!(prune_dir(d.path(), &r, NOW, 0).unwrap(), 256);
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 44);
    assert_eq!(prune_dir(d.path(), &r, NOW, 0).unwrap(), 44);
}

#[test]
fn the_offset_reaches_old_files_that_young_ones_sort_in_front_of() {
    let d = TempDir::new("pr-rot");
    for i in 0..300 {
        old_file(&d, &format!("a{i:03}.jsonl"), NOW);
        old_file(&d, &format!("b{i:03}.jsonl"), NOW - 10_000);
    }
    let none = live(&[]);
    let r = rule(&none, 1_000, 256);
    let old_left = || {
        fs::read_dir(d.path())
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with('b')
            })
            .count()
    };
    // From the start only the young files are looked at.
    assert_eq!(prune_dir(d.path(), &r, NOW, 0).unwrap(), 0);
    // 900 is 300 past a whole turn of 600 names: the first 256 old files.
    assert_eq!(prune_dir(d.path(), &r, NOW, 900).unwrap(), 256);
    assert_eq!(old_left(), 44);
    // 344 names are left, the last 44 of them old: offset 300 reaches them and wraps.
    assert_eq!(prune_dir(d.path(), &r, NOW, 300).unwrap(), 44);
    assert_eq!(old_left(), 0);
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 300);
}

#[test]
fn a_live_sessions_files_get_the_longer_age() {
    let d = TempDir::new("pr-live");
    let day = 86_400_000;
    let live_ids = live(&["live"]);
    let none = live(&[]);
    let r = PruneRule {
        keep: &none,
        max_age_ms: 7 * day,
        live: &live_ids,
        live_max_age_ms: 30 * day,
        max_entries: 256,
    };
    let kept = old_file(&d, "live.jsonl", NOW - 30 * day);
    let past = old_file(&d, "live.json", NOW - 30 * day - 1);
    let dead = old_file(&d, "dead.jsonl", NOW - 7 * day - 1);
    let young = old_file(&d, "dead.json", NOW - 7 * day);
    assert_eq!(prune_dir(d.path(), &r, NOW, 0).unwrap(), 2);
    let exists = [&kept, &past, &dead, &young].map(|p| p.exists());
    assert_eq!(exists, [true, false, false, true]);
}

#[test]
fn prune_of_an_empty_directory_deletes_nothing_at_any_offset() {
    let d = TempDir::new("pr-empty");
    old_file(&d, "notes.txt", 0);
    let none = live(&[]);
    for offset in [0, 1, u64::MAX] {
        assert_eq!(
            prune_dir(d.path(), &rule(&none, 0, 10), NOW, offset).unwrap(),
            0
        );
    }
    assert!(d.path().join("notes.txt").exists());
}

#[test]
fn prune_of_a_missing_directory_is_an_error() {
    let d = TempDir::new("pr");
    let none = live(&[]);
    assert!(prune_dir(&d.path().join("absent"), &rule(&none, 0, 10), NOW, 0).is_err());
}

#[test]
fn prunable_ids_come_from_known_suffixes_only() {
    assert_eq!(prunable_id("s1.jsonl"), Some("s1"));
    assert_eq!(prunable_id("s1.jsonl.1"), Some("s1"));
    assert_eq!(prunable_id("s1.json"), Some("s1"));
    assert_eq!(prunable_id("s1.json.77.0.tmp"), Some("s1"));
    assert_eq!(prunable_id("s1.jsonl.2"), None);
    assert_eq!(prunable_id("s1.txt"), None);
    assert_eq!(prunable_id("a b.json"), None);
}
