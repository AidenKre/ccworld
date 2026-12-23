//! Tests for `setup::files`, each inside its own `TempDir`.

use super::*;
use crate::claude::settings_write::{MAX_SETTINGS, create_new_from, write_settings};
use crate::testutil::TempDir;
use std::fs::{File, Permissions};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

fn mode_of(path: &Path) -> u32 {
    fs::metadata(path).unwrap().mode() & 0o7777
}

fn own_uid(dir: &TempDir) -> u32 {
    fs::metadata(dir.path()).unwrap().uid()
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

const NONE: [&str; 0] = [];

fn is_race(e: &io::Error) -> bool {
    e.to_string()
        .contains("settings changed while editing, run again")
}

#[test]
fn write_settings_replaces_a_regular_file_keeping_its_mode_and_leaving_no_temp() {
    let dir = TempDir::new("write");
    let file = dir.write("settings.json", "{}");
    fs::set_permissions(&file, Permissions::from_mode(0o640)).unwrap();
    write_settings(&file, Some(b"{}"), b"{\"a\":1}").unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"{\"a\":1}");
    assert_eq!(mode_of(&file), 0o640);
    assert_eq!(names_in(dir.path()), ["settings.json"]);
}

#[test]
fn write_settings_creates_a_missing_file_private_to_its_owner() {
    let dir = TempDir::new("create");
    let file = dir.path().join("settings.json");
    write_settings(&file, None, b"{}").unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"{}");
    assert_eq!(mode_of(&file), 0o600);
    assert_eq!(names_in(dir.path()), ["settings.json"]);
}

#[test]
fn write_settings_through_a_symlink_keeps_the_link_and_edits_its_target() {
    let dir = TempDir::new("link");
    let target = dir.write("dotfiles/claude/settings.json", "{}");
    fs::create_dir(dir.path().join("home")).unwrap();
    let link = dir.path().join("home/settings.json");
    symlink("../dotfiles/claude/settings.json", &link).unwrap();
    write_settings(&link, Some(b"{}"), b"[1]").unwrap();
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        fs::read_link(&link).unwrap(),
        Path::new("../dotfiles/claude/settings.json")
    );
    assert_eq!(fs::read(&target).unwrap(), b"[1]");
    assert_eq!(names_in(&dir.path().join("home")), ["settings.json"]);
    assert_eq!(
        names_in(&dir.path().join("dotfiles/claude")),
        ["settings.json"]
    );
}

#[test]
fn write_settings_refuses_when_the_file_changed_since_it_was_read() {
    let dir = TempDir::new("race");
    let file = dir.write("settings.json", "{\"by\":\"claude\"}");
    let err = write_settings(&file, Some(b"{}"), b"[1]").unwrap_err();
    assert!(is_race(&err), "{err}");
    assert_eq!(fs::read(&file).unwrap(), b"{\"by\":\"claude\"}");
    assert_eq!(names_in(dir.path()), ["settings.json"]);
}

#[test]
fn write_settings_refuses_when_a_file_appeared_that_was_absent() {
    let dir = TempDir::new("appeared");
    let file = dir.write("settings.json", "{}");
    let err = write_settings(&file, None, b"[1]").unwrap_err();
    assert!(is_race(&err), "{err}");
    assert_eq!(fs::read(&file).unwrap(), b"{}");
}

#[test]
fn write_settings_refuses_when_the_file_vanished() {
    let dir = TempDir::new("vanished");
    let file = dir.path().join("settings.json");
    let err = write_settings(&file, Some(b"{}"), b"[1]").unwrap_err();
    assert!(is_race(&err), "{err}");
    assert!(fs::symlink_metadata(&file).is_err());
    assert_eq!(names_in(dir.path()), NONE);
}

#[test]
fn a_link_moved_to_another_file_counts_as_a_change() {
    let dir = TempDir::new("moved");
    let file = dir.write("settings.json", "{}");
    let other = dir.write("other.json", "{}");
    let err = check_unchanged(&file, &other, Some(b"{}")).unwrap_err();
    assert!(is_race(&err), "{err}");
    check_unchanged(&file, &fs::canonicalize(&file).unwrap(), Some(b"{}")).unwrap();
}

#[test]
fn write_settings_refuses_a_target_under_a_regular_file() {
    let dir = TempDir::new("notdir");
    let plain = dir.write("plain", "x");
    assert!(write_settings(&plain.join("settings.json"), None, b"{}").is_err());
    assert_eq!(fs::read(&plain).unwrap(), b"x");
    assert_eq!(names_in(dir.path()), ["plain"]);
}

#[test]
fn write_settings_refuses_a_read_only_file_and_writes_nothing() {
    let dir = TempDir::new("ro-file");
    let file = dir.write("settings.json", "{}");
    fs::set_permissions(&file, Permissions::from_mode(0o444)).unwrap();
    let err = write_settings(&file, Some(b"{}"), b"[1]").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::PermissionDenied);
    assert!(err.to_string().contains("read-only"), "{err}");
    assert_eq!(fs::read(&file).unwrap(), b"{}");
    assert_eq!(names_in(dir.path()), ["settings.json"]);
}

#[test]
fn resolve_target_refuses_a_read_only_directory() {
    let dir = TempDir::new("ro-dir");
    let file = dir.write("store/settings.json", "{}");
    let store = dir.path().join("store");
    fs::set_permissions(&store, Permissions::from_mode(0o555)).unwrap();
    let err = resolve_target(&file).unwrap_err();
    fs::set_permissions(&store, Permissions::from_mode(0o755)).unwrap();
    assert_eq!(err.kind(), ErrorKind::PermissionDenied);
    assert!(err.to_string().contains("read-only"), "{err}");
}

#[test]
fn resolve_target_follows_links_and_keeps_a_missing_name() {
    let dir = TempDir::new("resolve");
    let real = fs::canonicalize(dir.path()).unwrap();
    let file = dir.write("a/settings.json", "{}");
    let link = dir.path().join("link.json");
    symlink(&file, &link).unwrap();
    assert_eq!(resolve_target(&link).unwrap(), real.join("a/settings.json"));
    assert_eq!(
        resolve_target(&dir.path().join("a/new.json")).unwrap(),
        real.join("a/new.json")
    );
}

#[test]
fn resolve_target_refuses_a_dangling_link_a_directory_and_a_bare_root() {
    let dir = TempDir::new("odd");
    let dangling = dir.path().join("dangling.json");
    symlink("missing.json", &dangling).unwrap();
    assert!(resolve_target(&dangling).is_err());
    fs::create_dir(dir.path().join("sub")).unwrap();
    let err = resolve_target(&dir.path().join("sub")).unwrap_err();
    assert!(err.to_string().contains("not a regular file"), "{err}");
    assert!(resolve_target(Path::new("/")).is_err());
}

#[test]
fn write_settings_refuses_duplicate_keys_before_or_after() {
    let dir = TempDir::new("dups");
    let dup = b"{\"hooks\":{},\"hooks\":{}}";
    let file = dir.path().join("settings.json");
    fs::write(&file, dup).unwrap();
    let err = write_settings(&file, Some(dup), b"{}").unwrap_err();
    assert!(err.to_string().contains("same key twice"), "{err}");
    assert_eq!(fs::read(&file).unwrap(), dup);
    fs::write(&file, b"{}").unwrap();
    let err = write_settings(&file, Some(b"{}"), dup).unwrap_err();
    assert!(err.to_string().contains("same key twice"), "{err}");
    assert_eq!(fs::read(&file).unwrap(), b"{}");
    assert_eq!(names_in(dir.path()), ["settings.json"]);
}

#[test]
fn write_settings_refuses_new_bytes_that_are_not_json() {
    let dir = TempDir::new("raw");
    let file = dir.write("settings.json", "not json");
    for bytes in [&b"not json"[..], &[0xff, b'{'], b""] {
        let err = write_settings(&file, Some(b"not json"), bytes).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
        assert!(err.to_string().contains("not JSON"), "{err}");
    }
    assert_eq!(fs::read(&file).unwrap(), b"not json");
    assert_eq!(names_in(dir.path()), ["settings.json"]);
}

#[test]
fn write_settings_compares_an_expected_that_is_not_json_as_bytes() {
    let dir = TempDir::new("raw-expected");
    let file = dir.write("settings.json", "not json");
    write_settings(&file, Some(b"not json"), b"{}").unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"{}");
}

#[test]
fn a_file_created_in_place_of_an_absent_one_is_never_overwritten() {
    let dir = TempDir::new("appeared-late");
    let tmp = dir.write("new.tmp", "[1]");
    let target = dir.write("settings.json", "{\"by\":\"claude\"}");
    let err = create_new_from(&tmp, &target).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::AlreadyExists);
    assert!(is_race(&err), "{err}");
    assert!(err.to_string().contains("created meanwhile"), "{err}");
    assert_eq!(fs::read(&target).unwrap(), b"{\"by\":\"claude\"}");
    fs::remove_file(&target).unwrap();
    create_new_from(&tmp, &target).unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"[1]");
}

#[test]
fn a_failed_hard_link_names_the_directory_and_what_it_needs() {
    let dir = TempDir::new("no-link");
    let target = dir.path().join("settings.before.json");
    let err = link_new(&dir.path().join("missing.tmp"), &target).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NotFound);
    let message = err.to_string();
    assert!(
        message.contains(&dir.path().display().to_string()),
        "{message}"
    );
    assert!(message.contains("supports hard links"), "{message}");
}

#[test]
fn delete_settings_removes_the_file_only_when_unchanged() {
    let dir = TempDir::new("delete");
    let file = dir.write("settings.json", "{\"a\":1}");
    let err = delete_settings(&file, b"{}").unwrap_err();
    assert!(is_race(&err), "{err}");
    assert_eq!(fs::read(&file).unwrap(), b"{\"a\":1}");
    delete_settings(&file, b"{\"a\":1}").unwrap();
    assert_eq!(names_in(dir.path()), NONE);
}

#[test]
fn delete_settings_refuses_a_symlink_and_changes_nothing() {
    let dir = TempDir::new("delete-link");
    let target = dir.write("real.json", "{}");
    let link = dir.path().join("settings.json");
    symlink(&target, &link).unwrap();
    let err = delete_settings(&link, b"{}").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Unsupported);
    assert!(err.to_string().contains("symlink"), "{err}");
    assert_eq!(fs::read_link(&link).unwrap(), target);
    assert_eq!(fs::read(&target).unwrap(), b"{}");
    assert_eq!(names_in(dir.path()), ["real.json", "settings.json"]);
}

#[test]
fn a_file_too_large_to_compare_is_an_error_not_absent() {
    let dir = TempDir::new("large");
    let file = dir.path().join("big.json");
    File::create(&file)
        .unwrap()
        .set_len(MAX_SETTINGS + 1)
        .unwrap();
    let err = read_whole(&file).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidData);
    fs::write(&file, b"x").unwrap();
    assert_eq!(read_whole(&file).unwrap(), Some(b"x".to_vec()));
    assert_eq!(read_whole(&dir.path().join("none")).unwrap(), None);
}

#[test]
fn images_live_in_a_private_dir_with_private_files() {
    let dir = TempDir::new("images");
    let setup = dir.path().join("state/setup");
    let images = Images::open(&setup, own_uid(&dir)).unwrap();
    assert_eq!(mode_of(&setup), 0o700);
    assert!(images.save_before(&Before::Bytes(b"{}".to_vec())).unwrap());
    images.save_after(b"[1]").unwrap();
    assert_eq!(mode_of(&setup.join("settings.before.json")), 0o600);
    assert_eq!(mode_of(&setup.join("settings.after.json")), 0o600);
    assert_eq!(
        names_in(&setup),
        ["settings.after.json", "settings.before.json"]
    );
}

#[test]
fn images_open_refuses_a_dir_others_can_write() {
    let dir = TempDir::new("open-shared");
    let setup = dir.path().join("setup");
    fs::create_dir(&setup).unwrap();
    fs::set_permissions(&setup, Permissions::from_mode(0o777)).unwrap();
    let err = Images::open(&setup, own_uid(&dir)).err().unwrap();
    assert_eq!(err.kind(), ErrorKind::PermissionDenied);
}

#[test]
fn save_before_keeps_the_first_copy() {
    let dir = TempDir::new("before");
    let images = Images::open(&dir.path().join("setup"), own_uid(&dir)).unwrap();
    assert_eq!(images.before().unwrap(), None);
    assert!(
        images
            .save_before(&Before::Bytes(b"first".to_vec()))
            .unwrap()
    );
    assert!(
        !images
            .save_before(&Before::Bytes(b"second".to_vec()))
            .unwrap()
    );
    assert!(!images.save_before(&Before::Absent).unwrap());
    assert_eq!(
        images.before().unwrap(),
        Some(Before::Bytes(b"first".to_vec()))
    );
    assert_eq!(
        names_in(&dir.path().join("setup")),
        ["settings.before.json"]
    );
}

#[test]
fn an_absent_before_round_trips_and_is_kept() {
    let dir = TempDir::new("absent");
    let images = Images::open(&dir.path().join("setup"), own_uid(&dir)).unwrap();
    assert!(images.save_before(&Before::Absent).unwrap());
    assert!(!images.save_before(&Before::Bytes(b"{}".to_vec())).unwrap());
    assert_eq!(images.before().unwrap(), Some(Before::Absent));
    let marker = dir.path().join("setup/settings.before.absent");
    assert_eq!(mode_of(&marker), 0o600);
    assert_eq!(
        names_in(&dir.path().join("setup")),
        ["settings.before.absent"]
    );
}

#[test]
fn save_after_replaces_and_clear_removes_everything() {
    let dir = TempDir::new("after");
    let setup = dir.path().join("setup");
    let images = Images::open(&setup, own_uid(&dir)).unwrap();
    assert_eq!(images.after().unwrap(), None);
    images.save_after(b"one").unwrap();
    images.save_after(b"two").unwrap();
    assert_eq!(images.after().unwrap(), Some(b"two".to_vec()));
    images.save_before(&Before::Absent).unwrap();
    images.clear().unwrap();
    assert_eq!(names_in(&setup), NONE);
    assert_eq!(images.before().unwrap(), None);
    assert_eq!(images.after().unwrap(), None);
    images.clear().unwrap();
    assert!(images.save_before(&Before::Bytes(b"new".to_vec())).unwrap());
    images.clear().unwrap();
    assert_eq!(names_in(&setup), NONE);
}

#[test]
fn save_before_leaves_no_temp_when_a_copy_exists() {
    let dir = TempDir::new("no-temp");
    let setup = dir.path().join("setup");
    let images = Images::open(&setup, own_uid(&dir)).unwrap();
    images.save_before(&Before::Bytes(b"a".to_vec())).unwrap();
    assert!(!publish_new(&setup.join("settings.before.json"), b"b").unwrap());
    assert_eq!(names_in(&setup), ["settings.before.json"]);
    assert_eq!(fs::read(setup.join("settings.before.json")).unwrap(), b"a");
}

#[test]
fn sync_dir_needs_a_parent_directory() {
    let dir = TempDir::new("sync");
    sync_dir(&dir.write("f", "x")).unwrap();
    assert_eq!(
        sync_dir(Path::new("/")).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    assert!(sync_dir(&dir.path().join("gone/f")).is_err());
}

#[test]
fn clear_reports_an_image_it_cannot_remove() {
    let dir = TempDir::new("clear-dir");
    let setup = dir.path().join("setup");
    let images = Images::open(&setup, own_uid(&dir)).unwrap();
    fs::create_dir(setup.join("settings.after.json")).unwrap();
    assert!(images.clear().is_err());
}
