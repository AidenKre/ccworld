use super::*;
use crate::testutil::TempDir;
use std::fs;
use std::os::unix::fs::PermissionsExt;

fn file(dir: &TempDir) -> PathBuf {
    dir.path().join("names.json")
}

#[test]
fn set_persists_and_load_reads_it_back() {
    let dir = TempDir::new("names");
    let mut f = NamesFile::load(file(&dir));
    f.set("abc-1", Some("my \"ship\""), 10).unwrap();
    let g = NamesFile::load(file(&dir));
    assert_eq!(g.get("abc-1"), Some("my \"ship\""));
    assert_eq!(g.all()["abc-1"], "my \"ship\"");
    assert_eq!(g.get("other"), None);
}

#[test]
fn set_none_removes() {
    let dir = TempDir::new("names");
    let mut f = NamesFile::load(file(&dir));
    f.set("a", Some("x"), 1).unwrap();
    f.set("a", None, 2).unwrap();
    assert_eq!(f.get("a"), None);
    assert_eq!(NamesFile::load(file(&dir)).get("a"), None);
}

#[test]
fn empty_name_after_cleaning_removes() {
    let dir = TempDir::new("names");
    let mut f = NamesFile::load(file(&dir));
    f.set("a", Some("x"), 1).unwrap();
    f.set("a", Some(" \u{7} "), 2).unwrap();
    assert_eq!(f.get("a"), None);
}

#[test]
fn file_is_private() {
    let dir = TempDir::new("names");
    let mut f = NamesFile::load(file(&dir));
    f.set("a", Some("x"), 1).unwrap();
    let mode = fs::metadata(file(&dir)).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn invalid_id_is_refused() {
    let dir = TempDir::new("names");
    let mut f = NamesFile::load(file(&dir));
    assert!(f.set("../x", Some("n"), 1).is_err());
    assert!(f.set("", Some("n"), 1).is_err());
    assert!(f.set(&"a".repeat(129), Some("n"), 1).is_err());
    assert!(f.set(&"a".repeat(128), Some("n"), 1).is_ok());
    f.set("a", Some("n"), 1).unwrap();
    assert!(f.carry("a", "b/c", 2).is_err());
    assert_eq!(f.get("a"), Some("n"));
}

#[test]
fn hand_written_file_keeps_only_what_is_valid() {
    let dir = TempDir::new("names");
    let text = r#"{"v":1,"names":{"../x":{"name":"bad","seen":1},"n":{"name":5,"seen":1},
        "bel":{"name":"a\u0007b","seen":7},"ok":{"name":"fine","seen":3},"noseen":{"name":"z"},
        "long":{"name":"abcdefghijklmnopqrstuvwxyzabcdefghijklmnop","seen":1}}}"#;
    fs::write(file(&dir), text).unwrap();
    let f = NamesFile::load(file(&dir));
    let all = f.all();
    assert_eq!(all.len(), 4);
    assert_eq!(all["bel"], "ab");
    assert_eq!(all["ok"], "fine");
    assert_eq!(all["noseen"], "z");
    assert_eq!(all["long"], "abcdefghijklmnopqrstuvwxyzabcdefghijklm…");
}

#[test]
fn garbage_and_missing_files_are_empty() {
    let dir = TempDir::new("names");
    assert!(NamesFile::load(file(&dir)).all().is_empty());
    fs::write(file(&dir), "not json").unwrap();
    assert!(NamesFile::load(file(&dir)).all().is_empty());
    fs::write(file(&dir), r#"{"v":1,"names":[1]}"#).unwrap();
    assert!(NamesFile::load(file(&dir)).all().is_empty());
}

#[test]
fn oversized_file_is_empty() {
    assert_eq!(MAX_FILE, 262_144);
    let dir = TempDir::new("names");
    let head = r#"{"v":1,"names":{"a":{"name":"x","seen":1}},"pad":""#;
    let tail = "\"}";
    let ok = format!(
        "{head}{}{tail}",
        " ".repeat(262_144 - head.len() - tail.len())
    );
    assert_eq!(ok.len(), 262_144);
    fs::write(file(&dir), &ok).unwrap();
    assert_eq!(NamesFile::load(file(&dir)).get("a"), Some("x"));
    fs::write(file(&dir), format!("{ok} ")).unwrap();
    assert!(NamesFile::load(file(&dir)).all().is_empty());
}

#[test]
fn last_duplicate_key_wins() {
    let dir = TempDir::new("names");
    let text = r#"{"v":1,"names":{"a":{"name":"first","seen":1},"a":{"name":"x","name":"last","seen":2}}}"#;
    fs::write(file(&dir), text).unwrap();
    let f = NamesFile::load(file(&dir));
    assert_eq!(f.all().len(), 1);
    assert_eq!(f.get("a"), Some("last"));
    assert_eq!(f.entries["a"].1, 2);
}

#[test]
fn carry_moves_the_name() {
    let dir = TempDir::new("names");
    let mut f = NamesFile::load(file(&dir));
    f.set("old", Some("keep"), 1).unwrap();
    f.carry("old", "new", 2).unwrap();
    assert_eq!(f.get("new"), Some("keep"));
    assert_eq!(f.get("old"), None);
    let g = NamesFile::load(file(&dir));
    assert_eq!(g.get("new"), Some("keep"));
    assert_eq!(g.get("old"), None);
}

#[test]
fn carry_without_a_name_is_a_no_op() {
    let dir = TempDir::new("names");
    let mut f = NamesFile::load(file(&dir));
    f.carry("old", "new", 2).unwrap();
    assert_eq!(f.get("new"), None);
    assert!(!file(&dir).exists());
}

#[test]
fn touch_prunes_by_age_and_stamps_live_ids() {
    const THIRTY_DAYS: u64 = 2_592_000_000;
    assert_eq!(KEEP_MS, THIRTY_DAYS);
    let dir = TempDir::new("names");
    let mut f = NamesFile::load(file(&dir));
    let now = 2 * THIRTY_DAYS;
    f.set("kept", Some("a"), 2_592_000_001).unwrap();
    f.set("dropped", Some("b"), now - THIRTY_DAYS).unwrap();
    f.set("live", Some("c"), 1).unwrap();
    f.touch_and_save(&["live".to_string(), "ghost".to_string()], now)
        .unwrap();
    let all = f.all();
    assert_eq!(all.keys().collect::<Vec<_>>(), ["kept", "live"]);
    assert_eq!(f.entries["live"].1, now);
    assert_eq!(f.entries["kept"].1, 2_592_000_001);
    assert_eq!(NamesFile::load(file(&dir)).all(), all);
}

#[test]
fn future_stamp_is_restamped_and_ages_out_later() {
    const THIRTY_DAYS: u64 = 2_592_000_000;
    let dir = TempDir::new("names");
    fs::write(
        file(&dir),
        format!(
            r#"{{"v":1,"names":{{"a":{{"name":"x","seen":{}}}}}}}"#,
            u64::MAX
        ),
    )
    .unwrap();
    let mut f = NamesFile::load(file(&dir));
    let now = 1_000;
    f.touch_and_save(&[], now).unwrap();
    assert_eq!(f.entries["a"].1, now);
    f.touch_and_save(&[], now + THIRTY_DAYS - 1).unwrap();
    assert_eq!(f.get("a"), Some("x"));
    f.touch_and_save(&[], now + THIRTY_DAYS).unwrap();
    assert_eq!(f.get("a"), None);
}

#[test]
fn two_instances_keep_each_others_renames() {
    let dir = TempDir::new("names");
    let mut a = NamesFile::load(file(&dir));
    let mut b = NamesFile::load(file(&dir));
    a.set("s1", Some("one"), 1).unwrap();
    b.set("s2", Some("two"), 2).unwrap();
    let on_disk = NamesFile::load(file(&dir));
    assert_eq!(on_disk.get("s1"), Some("one"));
    assert_eq!(on_disk.get("s2"), Some("two"));
    assert_eq!(b.all(), on_disk.all());
    b.set("s1", None, 3).unwrap();
    a.set("s3", Some("three"), 4).unwrap();
    let all = NamesFile::load(file(&dir)).all();
    assert_eq!(all.keys().collect::<Vec<_>>(), ["s2", "s3"]);
}

#[test]
fn set_refuses_to_overwrite_a_corrupt_file() {
    let dir = TempDir::new("names");
    fs::write(file(&dir), "not json").unwrap();
    let mut f = NamesFile::load(file(&dir));
    assert!(f.set("a", Some("n"), 1).is_err());
    assert_eq!(f.get("a"), None);
    assert_eq!(fs::read_to_string(file(&dir)).unwrap(), "not json");
}

#[test]
fn touch_keeps_renames_another_instance_wrote() {
    let dir = TempDir::new("names");
    let mut a = NamesFile::load(file(&dir));
    let mut b = NamesFile::load(file(&dir));
    a.set("s1", Some("one"), 1).unwrap();
    b.touch_and_save(&["s1".to_string()], 5).unwrap();
    assert_eq!(NamesFile::load(file(&dir)).get("s1"), Some("one"));
}

#[test]
fn carry_keeps_other_instances_renames_and_carries_theirs() {
    let dir = TempDir::new("names");
    let mut a = NamesFile::load(file(&dir));
    let mut c = NamesFile::load(file(&dir));
    a.set("s2", Some("two"), 1).unwrap();
    a.set("s9", Some("nine"), 2).unwrap();
    c.carry("s2", "s3", 3).unwrap();
    let all = NamesFile::load(file(&dir)).all();
    assert_eq!(all.keys().collect::<Vec<_>>(), ["s3", "s9"]);
    assert_eq!(all["s3"], "two");
    assert_eq!(c.all(), all);
}

#[test]
fn set_and_touch_leave_a_file_they_cannot_read_whole_alone() {
    let dir = TempDir::new("names");
    let mut f = NamesFile::load(file(&dir));
    let big = format!(
        "{{\"v\":1,\"names\":{{}},\"pad\":\"{}\"}}",
        " ".repeat(262_144)
    );
    fs::write(file(&dir), &big).unwrap();
    assert!(f.set("a", Some("n"), 1).is_err());
    assert!(f.touch_and_save(&[], 1).is_err());
    assert!(f.carry("a", "b", 1).is_err());
    assert_eq!(fs::read_to_string(file(&dir)).unwrap(), big);
    let bytes = b"{\"v\":1,\"names\":{},\"x\":\"\xff\"}";
    fs::write(file(&dir), bytes).unwrap();
    assert!(f.set("a", Some("n"), 1).is_err());
    assert_eq!(fs::read(file(&dir)).unwrap(), bytes);
}

#[test]
fn failed_write_leaves_memory_unchanged() {
    let dir = TempDir::new("names");
    let blocker = dir.write("blocker", "x");
    let mut f = NamesFile::load(blocker.join("names.json"));
    assert!(f.set("a", Some("n"), 1).is_err());
    assert_eq!(f.get("a"), None);
    f.entries.insert("b".into(), ("m".into(), 1));
    assert!(f.set("b", None, 2).is_err());
    assert_eq!(f.get("b"), Some("m"));
    assert!(f.carry("b", "c", 2).is_err());
    assert_eq!(f.get("b"), Some("m"));
    assert!(f.touch_and_save(&[], KEEP_MS * 3).is_err());
    assert_eq!(f.get("b"), Some("m"));
}
