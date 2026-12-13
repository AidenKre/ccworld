//! Tests of the compact file record: names inline and long, sessions read out of names and
//! folders, and folders shared by neighbours.

use std::mem::size_of;

use super::*;

fn session_file(folder: &Arc<Folder>, name: &str) -> Option<FileMeta> {
    FileMeta::of_session(folder, OsStr::new(name), 7, [8, 9])
}

#[test]
fn a_session_file_has_its_session_from_its_name_and_its_path_from_its_folder() {
    let folder = Folders::default().at(Path::new("/p/proj"), "");
    let file = session_file(&folder, "abc.def.jsonl").unwrap();
    assert_eq!(file.session(), "abc.def");
    assert_eq!(file.path(), Path::new("/p/proj/abc.def.jsonl"));
    assert_eq!(
        file.parts(),
        (Path::new("/p/proj"), OsStr::new("abc.def.jsonl"))
    );
    assert!(!file.subagent);
    assert_eq!((file.len, file.mtime_ms, file.born_ms), (7, 8, 9));
}

#[test]
fn a_subagent_file_has_the_session_of_its_folder_whatever_its_name() {
    let folder = Folders::default().at(Path::new("/p/proj/s1/subagents"), "s1");
    let file = FileMeta::of_subagent(&folder, OsStr::new("agent-x.jsonl"), 3, [4, 5]);
    assert_eq!(file.session(), "s1");
    assert_eq!(file.path(), Path::new("/p/proj/s1/subagents/agent-x.jsonl"));
    assert!(file.subagent);
    assert_eq!((file.len, file.mtime_ms, file.born_ms), (3, 4, 5));
}

#[test]
fn only_a_named_session_with_the_extension_is_a_transcript() {
    let folder = Folders::default().at(Path::new("/p"), "");
    assert!(session_file(&folder, "s.jsonl").is_some());
    assert!(session_file(&folder, ".jsonl").is_none());
    assert!(session_file(&folder, "s.json").is_none());
    assert!(session_file(&folder, "s.jsonl.bak").is_none());
    assert!(session_file(&folder, "jsonl").is_none());
    let odd = OsStr::from_bytes(b"\xff.jsonl");
    assert!(FileMeta::of_session(&folder, odd, 0, [0, 0]).is_none());
}

#[test]
fn names_of_every_length_come_back_whole() {
    let folder = Folders::default().at(Path::new("/p"), "");
    for len in [1, INLINE - 1, INLINE, INLINE + 1, 255] {
        let name = format!("{}.jsonl", "n".repeat(len));
        let file = session_file(&folder, &name).unwrap();
        assert_eq!(file.path(), Path::new("/p").join(&name), "{len}");
        assert_eq!(file.session().len(), len);
    }
}

#[test]
fn a_name_that_is_not_utf8_is_kept_for_a_subagent_file() {
    let folder = Folders::default().at(Path::new("/p"), "s");
    let name = OsStr::from_bytes(b"agent-\xff\xfe.jsonl");
    let file = FileMeta::of_subagent(&folder, name, 0, [0, 0]);
    assert_eq!(file.parts().1, name);
    assert_eq!(file.path(), Path::new("/p").join(name));
    assert_eq!(file.session(), "s");
}

#[test]
fn the_inline_name_leaves_no_bytes_of_an_earlier_longer_one() {
    let folder = Folders::default().at(Path::new("/p"), "");
    let long = session_file(&folder, &format!("{}.jsonl", "z".repeat(30))).unwrap();
    let short = session_file(&folder, "a.jsonl").unwrap();
    assert_eq!(short.path(), Path::new("/p/a.jsonl"));
    assert_ne!(long, short);
    assert_eq!(short, short.clone());
}

#[test]
fn neighbours_in_one_folder_share_it_and_a_different_folder_or_session_does_not() {
    let mut folders = Folders::default();
    let a = folders.at(Path::new("/p/a"), "");
    assert!(Arc::ptr_eq(&a, &folders.at(Path::new("/p/a"), "")));
    assert!(!Arc::ptr_eq(&a, &folders.at(Path::new("/p/b"), "")));
    let b = folders.at(Path::new("/p/b"), "");
    assert!(!Arc::ptr_eq(&b, &folders.at(Path::new("/p/b"), "s")));
    let other = folders.at(Path::new("/p/b"), "s");
    assert_eq!(other.session.as_ref(), "s");
    assert_eq!(other.path, Path::new("/p/b"));
}

#[test]
fn a_session_folder_is_shared_across_subagent_folders_listed_between() {
    let mut folders = Folders::default();
    let project = folders.at(Path::new("/p/proj"), "");
    let subagents = folders.at(Path::new("/p/proj/s3/subagents"), "s3");
    let project_again = folders.at(Path::new("/p/proj"), "");
    let subagents_again = folders.at(Path::new("/p/proj/s3/subagents"), "s3");
    assert!(Arc::ptr_eq(&project, &project_again));
    assert!(Arc::ptr_eq(&subagents, &subagents_again));
    assert!(!Arc::ptr_eq(&project, &subagents));
}

#[test]
fn a_record_is_no_larger_than_a_name_a_path_and_three_numbers() {
    // The listing is a few thousand records in one block; a growing record grows the peak.
    assert!(size_of::<FileMeta>() <= 104, "{}", size_of::<FileMeta>());
}
