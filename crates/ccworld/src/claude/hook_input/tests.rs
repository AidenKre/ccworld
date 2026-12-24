//! Tests for the hashes an edit adds to its event line, on folders written by hand.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::events::EventLine;
use crate::hook::{HookDirs, run_hook};
use crate::testutil::TempDir;

use super::event_from_hook_json;

/// A call of `tool` on `path`, sent with `event` from `cwd`.
fn payload(event: &str, tool: &str, key: &str, cwd: &str, path: &str) -> String {
    format!(
        r#"{{"session_id":"s1","cwd":"{cwd}","hook_event_name":"{event}","tool_name":"{tool}","tool_input":{{"{key}":"{path}"}}}}"#
    )
}

fn edit(cwd: &Path, path: &str) -> EventLine {
    let cwd = cwd.display().to_string();
    let text = payload("PostToolUse", "Edit", "file_path", &cwd, path);
    event_from_hook_json(&text, 1).unwrap()
}

/// A repository `harbour` with a linked worktree `elsewhere` beside it.
fn repository(name: &str) -> (TempDir, PathBuf, PathBuf) {
    let tmp = TempDir::new(name);
    let top = fs::canonicalize(tmp.path()).unwrap();
    let (main, linked) = (top.join("harbour"), top.join("elsewhere"));
    let admin = main.join(".git/worktrees/w");
    fs::create_dir_all(&admin).unwrap();
    fs::create_dir_all(main.join("src")).unwrap();
    fs::create_dir_all(linked.join("src")).unwrap();
    fs::write(linked.join(".git"), format!("gitdir: {}", admin.display())).unwrap();
    (tmp, main, linked)
}

#[test]
fn an_absolute_and_a_relative_path_name_one_file() {
    let (_tmp, main, _) = repository("hash-relative");
    let absolute = edit(&main, &main.join("src/routes.rs").display().to_string());
    assert!(absolute.file.is_some() && absolute.place.is_some());
    assert_ne!(absolute.file, absolute.place);
    for (cwd, path) in [
        (main.clone(), "src/routes.rs"),
        (main.clone(), "./src/./routes.rs"),
        (main.join("src"), "../src/routes.rs"),
    ] {
        let line = edit(&cwd, path);
        assert_eq!(
            (line.file, line.place),
            (absolute.file, absolute.place),
            "{path}"
        );
    }
    assert_ne!(edit(&main, "src/other.rs").file, absolute.file);
    assert_ne!(edit(&main, "src/other.rs").place, absolute.place);
}

#[test]
fn a_linked_worktree_shares_the_place_but_not_the_file() {
    let (_tmp, main, linked) = repository("hash-linked");
    let there = edit(&main, "src/routes.rs");
    let here = edit(&linked, "src/routes.rs");
    assert_eq!(here.place, there.place);
    assert!(here.place.is_some());
    assert_ne!(here.file, there.file);
}

#[test]
fn a_link_above_the_repository_names_the_same_file() {
    let (tmp, main, _) = repository("hash-link");
    let link = tmp.path().join("short");
    std::os::unix::fs::symlink(&main, &link).unwrap();
    let through = edit(&link, "src/routes.rs");
    let direct = edit(&main, "src/routes.rs");
    assert_eq!((through.file, through.place), (direct.file, direct.place));
}

#[test]
fn without_a_repository_there_is_no_place() {
    let tmp = TempDir::new("hash-loose");
    let line = edit(tmp.path(), "loose.rs");
    assert!(line.file.is_some());
    assert_eq!(line.place, None);
}

#[test]
fn a_broken_worktree_pointer_keeps_the_event_and_the_file() {
    let (_tmp, _, linked) = repository("hash-broken");
    fs::write(linked.join(".git"), "gitdir: nowhere").unwrap();
    let line = edit(&linked, "src/routes.rs");
    assert_eq!(line.event, "PostToolUse".into());
    assert!(line.file.is_some());
    assert_eq!(line.place, None);
}

#[test]
fn a_missing_or_unplaceable_path_adds_nothing() {
    for text in [
        payload("PostToolUse", "Edit", "other", "/srv/a", "x"),
        payload("PostToolUse", "Edit", "file_path", "/srv/a", ""),
        payload("PostToolUse", "Edit", "file_path", "", "x.rs"),
        payload("PostToolUse", "Edit", "file_path", "relative", "x.rs"),
        r#"{"session_id":"s1","hook_event_name":"PostToolUse","tool_name":"Edit"}"#.to_owned(),
    ] {
        let line = event_from_hook_json(&text, 1).unwrap();
        assert_eq!((line.file, line.place), (None, None), "{text}");
    }
}

#[test]
fn only_the_four_edit_tools_after_their_call_add_the_hashes() {
    let (_tmp, main, _) = repository("hash-tools");
    let cwd = main.display().to_string();
    let hashes = |event: &str, tool: &str, key: &str| {
        let text = payload(event, tool, key, &cwd, "src/routes.rs");
        let line = event_from_hook_json(&text, 1).unwrap();
        (line.file.is_some(), line.place.is_some())
    };
    for (tool, key) in [
        ("Edit", "file_path"),
        ("Write", "file_path"),
        ("MultiEdit", "file_path"),
        ("NotebookEdit", "notebook_path"),
    ] {
        assert_eq!(hashes("PostToolUse", tool, key), (true, true), "{tool}");
    }
    assert_eq!(hashes("PostToolUse", "Read", "file_path"), (false, false));
    for event in ["PreToolUse", "PostToolUseFailure", "PermissionRequest"] {
        assert_eq!(
            hashes(event, "Edit", "file_path"),
            (false, false),
            "{event}"
        );
    }
}

#[test]
fn the_event_file_holds_neither_the_folder_nor_the_whole_path() {
    let (tmp, main, linked) = repository("hash-private");
    let events = tmp.path().join("events");
    let sessions = tmp.path().join("sessions");
    let uid = fs::metadata(tmp.path()).unwrap().uid();
    let dirs = HookDirs {
        events: &events,
        statusline: &events,
        sessions: &sessions,
        uid,
    };
    for copy in [&main, &linked] {
        let path = copy.join("src/routes.rs").display().to_string();
        let text = payload(
            "PostToolUse",
            "Write",
            "file_path",
            &copy.display().to_string(),
            &path,
        );
        run_hook(&mut text.as_bytes(), &dirs, 1);
    }
    let written = fs::read_to_string(events.join("s1.jsonl")).unwrap();
    assert_eq!(written.matches(r#""place":""#).count(), 2, "{written}");
    assert!(written.contains(r#""detail":"routes.rs""#), "{written}");
    for secret in ["harbour", "elsewhere", "src"] {
        assert!(!written.contains(secret), "{written}");
    }
}
