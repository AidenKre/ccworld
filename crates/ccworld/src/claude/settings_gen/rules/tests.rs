//! Tests for where the saved approval is and how it is taken out, on hand-built directories.

use super::*;
use crate::testutil::TempDir;
use std::fs::File;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::time::Duration;

const RULE: &str = ".claude/settings.local.json";

/// A scratch directory and its path with links resolved, as `rule_file` reports it.
fn scratch() -> (TempDir, PathBuf) {
    let dir = TempDir::new("rules");
    let real = fs::canonicalize(dir.path()).unwrap();
    (dir, real)
}

/// Writes `text` as a rule file last modified at `ms`.
fn rule_at(dir: &TempDir, text: &str, ms: u64) -> PathBuf {
    let path = dir.write(RULE, text);
    let time = UNIX_EPOCH + Duration::from_millis(ms);
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(time)
        .unwrap();
    path
}

fn text(path: &Path) -> String {
    read_capped(path, MAX_SETTINGS).unwrap().unwrap()
}

#[test]
fn inside_a_repository_the_file_is_at_its_root() {
    let (dir, real) = scratch();
    fs::create_dir_all(dir.path().join("repo/.git")).unwrap();
    fs::create_dir_all(dir.path().join("repo/a/b")).unwrap();
    let want = real.join("repo").join(RULE);
    assert_eq!(rule_file(&dir.path().join("repo/a/b")), want);
    assert_eq!(rule_file(&dir.path().join("repo")), want);
}

/// A linked worktree `side` of the repository whose git directory is `git`, as git lays one
/// out: its `.git` file, and under `git/worktrees/side` the `commondir` and the link back.
fn worktree(dir: &TempDir, git: &str) {
    dir.write(&format!("{git}/worktrees/side/commondir"), "../..\n");
    let back = fs::canonicalize(dir.path()).unwrap().join("side/.git");
    dir.write(
        &format!("{git}/worktrees/side/gitdir"),
        &format!("{}\n", back.display()),
    );
    dir.write("side/.git", &format!("gitdir: ../{git}/worktrees/side\n"));
}

#[test]
fn a_linked_worktree_leads_to_the_main_repository() {
    let (dir, real) = scratch();
    worktree(&dir, "main/.git");
    fs::create_dir_all(dir.path().join("side/sub")).unwrap();
    let want = real.join("main").join(RULE);
    assert_eq!(rule_file(&dir.path().join("side/sub")), want);

    let absolute = real.join("main/.git/worktrees/side");
    dir.write("side/.git", &format!("gitdir: {}\r\n", absolute.display()));
    assert_eq!(rule_file(&dir.path().join("side")), want);

    // Newer git can write the link back relative to the git directory.
    dir.write("main/.git/worktrees/side/gitdir", "../../../../side/.git\n");
    assert_eq!(rule_file(&dir.path().join("side")), want);
}

#[test]
fn a_worktree_of_a_bare_repository_uses_the_repository() {
    let (dir, real) = scratch();
    worktree(&dir, "store.git");
    let want = real.join("store.git").join(RULE);
    assert_eq!(rule_file(&dir.path().join("side")), want);
}

#[test]
fn a_worktree_that_is_not_linked_back_is_its_own_root() {
    let (dir, real) = scratch();
    let own = real.join("side").join(RULE);
    let at = dir.path().join("side");
    let back = "main/.git/worktrees/side/gitdir";

    worktree(&dir, "main/.git");
    fs::remove_file(dir.path().join(back)).unwrap();
    assert_eq!(rule_file(&at), own, "no link back");

    dir.write("other/.git", "gitdir: ../main/.git/worktrees/side\n");
    dir.write(back, &format!("{}\n", real.join("other/.git").display()));
    assert_eq!(rule_file(&at), own, "linked back to another worktree");

    // A git directory that is not in the common directory's `worktrees`.
    dir.write("main/.git/elsewhere/side/commondir", "../..\n");
    let to_side = format!("{}\n", real.join("side/.git").display());
    dir.write("main/.git/elsewhere/side/gitdir", &to_side);
    dir.write("side/.git", "gitdir: ../main/.git/elsewhere/side\n");
    assert_eq!(rule_file(&at), own, "not under worktrees");
}

#[test]
fn a_git_file_that_leads_nowhere_is_its_own_root() {
    let (dir, real) = scratch();
    fs::create_dir_all(dir.path().join("super/.git/modules/part")).unwrap();
    // A submodule has no `commondir`; the others are damaged.
    for git_file in ["gitdir: ../.git/modules/part\n", "gitdir: gone\n", "junk"] {
        dir.write("super/part/.git", git_file);
        let want = real.join("super/part").join(RULE);
        assert_eq!(
            rule_file(&dir.path().join("super/part")),
            want,
            "{git_file}"
        );
    }
}

#[test]
fn outside_a_repository_the_file_is_in_the_directory() {
    // Not a temporary directory: that can itself lie inside a repository, as it does under
    // mutation testing. Nothing is written to either path.
    let existing = Path::new("/dev");
    assert_eq!(rule_file(existing), existing.join(RULE));
    let missing = Path::new("/nonexistent-ccw/keeper");
    assert_eq!(rule_file(missing), missing.join(RULE));
}

#[test]
fn a_link_to_a_directory_is_followed_first() {
    let (dir, real) = scratch();
    fs::create_dir_all(dir.path().join("repo/.git")).unwrap();
    fs::create_dir_all(dir.path().join("repo/sub")).unwrap();
    symlink(dir.path().join("repo/sub"), dir.path().join("link")).unwrap();
    let want = real.join("repo").join(RULE);
    assert_eq!(rule_file(&dir.path().join("link")), want);
}

const MIXED: &str = r#"{"zeta":1.50,"permissions":{"allow":["Read","SendMessage",
"SendMessage(x)","SendMessage"],"ask":["SendMessage"],"deny":["Bash"]},"more":{"a":null}}"#;

const CLEANED: &str = r#"{
  "zeta": 1.50,
  "permissions": {
    "allow": [
      "Read",
      "SendMessage(x)"
    ],
    "ask": [
      "SendMessage"
    ],
    "deny": [
      "Bash"
    ]
  },
  "more": {
    "a": null
  }
}
"#;

#[test]
fn an_older_rule_is_removed_and_everything_else_kept() {
    let (dir, _) = scratch();
    let path = rule_at(&dir, MIXED, 4_999);
    assert_eq!(expire(&path, Some(5_000)).unwrap(), Cleanup::Removed);
    assert_eq!(text(&path), CLEANED);
}

#[test]
fn a_file_modified_in_the_same_millisecond_loses_the_rule() {
    let (dir, _) = scratch();
    let path = rule_at(&dir, MIXED, 5_000);
    assert_eq!(expire(&path, Some(5_000)).unwrap(), Cleanup::Removed);
}

#[test]
fn a_newer_rule_survives_unless_there_is_no_cutoff() {
    let (dir, _) = scratch();
    let path = rule_at(&dir, MIXED, 5_001);
    assert_eq!(expire(&path, Some(5_000)).unwrap(), Cleanup::Newer);
    assert_eq!(text(&path), MIXED);
    assert_eq!(expire(&path, None).unwrap(), Cleanup::Removed);
    assert_eq!(text(&path), CLEANED);
}

#[test]
fn a_file_with_no_stale_rule_is_unchanged_byte_for_byte() {
    let (dir, _) = scratch();
    for odd in [
        "{ \"permissions\" :{\"allow\":[ \"Read\" ]},\t\"x\":1e3}",
        "{\"permissions\":{\"allow\":\"SendMessage\"}}\r\n",
        "{\"permissions\":{\"ask\":[\"SendMessage\"]}}",
        "{}",
    ] {
        let path = rule_at(&dir, odd, 1);
        for cutoff in [Some(5_000), None] {
            assert_eq!(expire(&path, cutoff).unwrap(), Cleanup::Unchanged);
            assert_eq!(text(&path), odd);
        }
    }
}

#[test]
fn an_absent_file_is_not_created() {
    let (dir, _) = scratch();
    let path = dir.path().join(RULE);
    assert_eq!(expire(&path, None).unwrap(), Cleanup::Absent);
    assert!(!dir.path().join(".claude").exists());
}

#[test]
fn a_file_that_is_not_a_json_object_is_reported_and_left() {
    let (dir, _) = scratch();
    for bad in [
        "not json SendMessage",
        "[\"SendMessage\"]",
        "",
        "{\"permissions\":{\"allow\":[]},\"permissions\":{\"allow\":[\"SendMessage\"]}}",
    ] {
        let path = rule_at(&dir, bad, 1);
        let error = expire(&path, None).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidData, "{bad:?}");
        assert_eq!(text(&path), bad);
    }
}

#[test]
fn an_unreadable_file_is_reported() {
    let (dir, _) = scratch();
    let path = dir.path().join(RULE);
    fs::create_dir_all(&path).unwrap();
    let error = expire(&path, None).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData);

    let looped = dir.path().join("looped.json");
    symlink(&looped, &looped).unwrap();
    assert!(expire(&looped, None).is_err());
}

#[test]
fn a_file_that_cannot_be_replaced_is_reported_and_left() {
    let (dir, _) = scratch();
    let path = rule_at(&dir, MIXED, 1);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
    let error = expire(&path, None).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::PermissionDenied);
    assert_eq!(text(&path), MIXED);
}
