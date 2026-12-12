//! Records the git commit this binary is built from, so `ccworld --version` and the header of
//! each profile run can name the code that produced them. Asks git only; a checkout without
//! git, or a tarball, gets `unknown`.
//!
//! Must not know: what the value is used for.

use std::path::Path;
use std::process::Command;

#[path = "src/build_name.rs"]
mod build_name;

/// What git prints for `args`, trimmed; `None` when git is missing or fails.
fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8(out.stdout).ok()?.trim().to_string())
}

/// Sets `CCWORLD_BUILD` to the short commit, with `-dirty` when tracked or new files differ
/// from it, or to `unknown`.
fn main() {
    // A commit moves the branch that HEAD names, not HEAD itself, so the ref store is watched
    // too: the refs directory for loose refs, packed-refs for the rest. The index changes on a
    // stage. Git gives the paths, which is right in a linked worktree, where `.git` is a file.
    // A path that does not exist is left out, since cargo would rerun on it every time.
    for path in ["HEAD", "index", "refs", "packed-refs"] {
        let found = git(&["rev-parse", "--git-path", path]).filter(|p| Path::new(p).exists());
        if let Some(p) = found {
            println!("cargo:rerun-if-changed={p}");
        }
    }
    // The tree status covers the whole workspace, so every crate's sources and manifest are
    // watched. A directory is scanned for any change inside it, so an unstaged edit reruns
    // this script. The package's own build.rs and manifest are inside `..`.
    for path in ["..", "../../Cargo.toml"] {
        println!("cargo:rerun-if-changed={path}");
    }
    // `--no-optional-locks` keeps git from rewriting the index while it looks, which would
    // make the index look changed to the next build.
    let hash = git(&["rev-parse", "--short", "HEAD"]);
    let status = git(&["--no-optional-locks", "status", "--porcelain"]);
    let build = build_name::name(hash.as_deref(), status.as_deref());
    println!("cargo:rustc-env=CCWORLD_BUILD={build}");
}
