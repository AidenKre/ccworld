//! Tests for `prune_dir`.

use super::*;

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
    let removed = prune_dir(d.path(), &live(&["keep"]), NOW, day, 256).unwrap();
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
    assert_eq!(
        prune_dir(d.path(), &live(&[]), NOW, 1_000, 256).unwrap(),
        256
    );
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 44);
    assert_eq!(
        prune_dir(d.path(), &live(&[]), NOW, 1_000, 256).unwrap(),
        44
    );
}

#[test]
fn prune_of_a_missing_directory_is_an_error() {
    let d = TempDir::new("pr");
    assert!(prune_dir(&d.path().join("absent"), &live(&[]), NOW, 0, 10).is_err());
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
