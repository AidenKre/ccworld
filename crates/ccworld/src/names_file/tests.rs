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
        "long":{"name":"abcdefghijklmnopqrstuvwxyz","seen":1}}}"#;
    fs::write(file(&dir), text).unwrap();
    let f = NamesFile::load(file(&dir));
    let all = f.all();
    assert_eq!(all.len(), 4);
    assert_eq!(all["bel"], "ab");
    assert_eq!(all["ok"], "fine");
    assert_eq!(all["noseen"], "z");
    assert_eq!(all["long"], "abcdefghijklmnopqrstuvw…");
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
    let dir = TempDir::new("names");
    let head = r#"{"v":1,"names":{"a":{"name":"x","seen":1}},"pad":""#;
    let tail = "\"}";
    let max = usize::try_from(MAX_FILE).unwrap();
    let fill = max - head.len() - tail.len();
    let ok = format!("{head}{}{tail}", " ".repeat(fill));
    assert_eq!(ok.len(), max);
    fs::write(file(&dir), &ok).unwrap();
    assert_eq!(NamesFile::load(file(&dir)).get("a"), Some("x"));
    fs::write(file(&dir), format!("{ok} ")).unwrap();
    assert!(NamesFile::load(file(&dir)).all().is_empty());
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
    let dir = TempDir::new("names");
    let mut f = NamesFile::load(file(&dir));
    let now = KEEP_MS * 2;
    f.set("kept", Some("a"), now - (KEEP_MS - 1)).unwrap();
    f.set("dropped", Some("b"), now - KEEP_MS).unwrap();
    f.set("live", Some("c"), 1).unwrap();
    f.touch_and_save(&["live".to_string(), "ghost".to_string()], now)
        .unwrap();
    let all = f.all();
    assert_eq!(all.keys().collect::<Vec<_>>(), ["kept", "live"]);
    assert_eq!(f.entries["live"].1, now);
    assert_eq!(NamesFile::load(file(&dir)).all(), all);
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
