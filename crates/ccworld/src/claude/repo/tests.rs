//! Tests for finding a repository's name, on folders and files written by hand.

use std::fs;
use std::path::Path;

use super::{Place, name_of, place_of};
use crate::testutil::TempDir;

fn mkdir(path: &Path) {
    fs::create_dir_all(path).unwrap();
}

#[test]
fn a_folder_with_a_git_folder_is_the_repository_and_so_is_one_below_it() {
    let tmp = TempDir::new("repo-plain");
    let top = tmp.path().join("harbour");
    mkdir(&top.join(".git"));
    mkdir(&top.join("src/deep"));
    assert_eq!(name_of(&top).as_deref(), Some("harbour"));
    assert_eq!(name_of(&top.join("src/deep")).as_deref(), Some("harbour"));
}

#[test]
fn a_linked_worktree_is_named_for_the_folder_holding_the_main_git_folder() {
    let tmp = TempDir::new("repo-worktree");
    let main = tmp.path().join("harbour");
    let admin = main.join(".git/worktrees/feature");
    let linked = tmp.path().join("elsewhere/feature-copy");
    mkdir(&admin);
    mkdir(&linked);
    fs::write(
        linked.join(".git"),
        format!("gitdir: {}\n", admin.display()),
    )
    .unwrap();
    assert_eq!(name_of(&linked).as_deref(), Some("harbour"));
}

#[test]
fn a_relative_gitdir_is_read_from_the_folder_holding_the_file() {
    let tmp = TempDir::new("repo-relative");
    let admin = tmp.path().join("harbour/.git/worktrees/w");
    let linked = tmp.path().join("linked");
    mkdir(&admin);
    mkdir(&linked);
    fs::write(linked.join(".git"), "gitdir: ../harbour/.git/worktrees/w").unwrap();
    assert_eq!(name_of(&linked).as_deref(), Some("harbour"));
}

#[test]
fn a_bare_repository_holding_a_worktree_is_named_for_itself() {
    let tmp = TempDir::new("repo-bare");
    let admin = tmp.path().join("fleet.git/worktrees/w");
    let linked = tmp.path().join("w");
    mkdir(&admin);
    mkdir(&linked);
    fs::write(linked.join(".git"), format!("gitdir: {}", admin.display())).unwrap();
    assert_eq!(name_of(&linked).as_deref(), Some("fleet.git"));
}

#[test]
fn a_git_file_for_a_submodule_names_the_folder_holding_it() {
    let tmp = TempDir::new("repo-submodule");
    let modules = tmp.path().join("top/.git/modules/sub");
    let sub = tmp.path().join("top/sub");
    mkdir(&modules);
    mkdir(&sub);
    fs::write(sub.join(".git"), format!("gitdir: {}", modules.display())).unwrap();
    assert_eq!(name_of(&sub).as_deref(), Some("sub"));
}

#[test]
fn no_repository_gives_none() {
    let tmp = TempDir::outside_repositories("repo-none");
    let dir = tmp.path().join("plain");
    mkdir(&dir);
    assert_eq!(name_of(&dir), None);
}

#[test]
fn a_deleted_directory_gives_none_even_below_a_repository() {
    let tmp = TempDir::new("repo-gone");
    mkdir(&tmp.path().join("harbour/.git"));
    assert_eq!(name_of(&tmp.path().join("harbour/removed")), None);
}

#[test]
fn a_git_file_that_points_nowhere_gives_none_and_so_does_one_that_is_not_a_pointer() {
    let tmp = TempDir::new("repo-dangling");
    let dir = tmp.path().join("lost");
    mkdir(&dir);
    fs::write(dir.join(".git"), "gitdir: /nonexistent/.git/worktrees/x\n").unwrap();
    assert_eq!(name_of(&dir), None);
    fs::write(dir.join(".git"), "not a pointer\n").unwrap();
    assert_eq!(name_of(&dir), None);
}

#[test]
fn a_file_has_the_main_folder_its_working_copy_and_its_path_inside() {
    let tmp = TempDir::new("repo-place");
    let top = fs::canonicalize(tmp.path()).unwrap();
    let main = top.join("harbour");
    let admin = main.join(".git/worktrees/w");
    let linked = top.join("linked");
    mkdir(&admin);
    mkdir(&linked);
    fs::write(linked.join(".git"), format!("gitdir: {}", admin.display())).unwrap();
    let inside = Path::new("src/new/a.rs").to_path_buf();
    for copy in [&main, &linked] {
        assert_eq!(
            place_of(&copy.join(&inside)),
            Some(Place {
                main: main.clone(),
                copy: copy.clone(),
                inside: inside.clone(),
            })
        );
    }
    assert_eq!(place_of(&top.join("loose.rs")), None);
    fs::write(linked.join(".git"), "gitdir: nowhere").unwrap();
    assert_eq!(place_of(&linked.join("a.rs")), None);
    fs::write(linked.join(".git"), "not a pointer").unwrap();
    assert_eq!(place_of(&linked.join("a.rs")), None);
}
