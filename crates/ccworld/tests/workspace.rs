//! Holds the workspace layout that ADR 0002 depends on: every crate under `crates/` is a
//! member, and every member takes its lint levels from `[workspace.lints]` and adds none of
//! its own, so the lint policy in CONSTRAINTS.md has exactly one copy.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The quoted entries of a manifest's one-line `members = [...]`; empty if there is none.
fn members(manifest: &str) -> Vec<String> {
    let list = manifest
        .lines()
        .find(|l| l.trim_start().starts_with("members"))
        .and_then(|l| l.split_once('['))
        .and_then(|(_, rest)| rest.split_once(']'))
        .map_or("", |(list, _)| list);
    list.split(',')
        .map(|m| m.trim().trim_matches('"').to_string())
        .filter(|m| !m.is_empty())
        .collect()
}

/// The non-blank, non-comment lines of the `[lints]` table in a manifest.
fn lints_table(manifest: &str) -> Vec<String> {
    manifest
        .lines()
        .map(str::trim)
        .skip_while(|l| *l != "[lints]")
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

#[test]
fn the_root_lists_the_three_crates() {
    let manifest = fs::read_to_string(root().join("Cargo.toml")).unwrap();
    assert_eq!(
        members(&manifest),
        ["crates/ccworld", "crates/term", "crates/json"]
    );
}

#[test]
fn every_member_takes_only_the_workspace_lints() {
    let root_manifest = fs::read_to_string(root().join("Cargo.toml")).unwrap();
    for member in members(&root_manifest) {
        let manifest = fs::read_to_string(root().join(&member).join("Cargo.toml")).unwrap();
        assert_eq!(
            lints_table(&manifest),
            ["workspace = true"],
            "{member}/Cargo.toml must have a [lints] table holding only `workspace = true`"
        );
        assert!(
            !manifest.lines().any(|l| l.trim().starts_with("[lints.")),
            "{member}/Cargo.toml must not set lint levels of its own"
        );
    }
}

#[test]
fn every_crate_directory_is_a_member() {
    let members = members(&fs::read_to_string(root().join("Cargo.toml")).unwrap());
    for entry in fs::read_dir(root().join("crates")).unwrap() {
        let entry = entry.unwrap();
        if !entry.path().join("Cargo.toml").exists() {
            continue;
        }
        let name = format!("crates/{}", entry.file_name().to_str().unwrap());
        assert!(members.contains(&name), "{name} is not a workspace member");
    }
}

#[test]
fn the_parsers_read_hand_written_manifests() {
    let manifest =
        "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n# why\n\n[lints.clippy]\n";
    assert_eq!(lints_table(manifest), ["workspace = true"]);
    let loosened = "[lints]\nworkspace = true\nunwrap_used = \"allow\"\n";
    assert_eq!(
        lints_table(loosened),
        ["workspace = true", "unwrap_used = \"allow\""]
    );
    assert_eq!(
        lints_table("[package]\nname = \"x\"\n"),
        Vec::<String>::new()
    );
    assert_eq!(
        members("[workspace]\nmembers = [\"a\", \"b/c\"]\n"),
        ["a", "b/c"]
    );
    assert_eq!(members("[package]\nname = \"x\"\n"), Vec::<String>::new());
}
