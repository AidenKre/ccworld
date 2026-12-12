//! Records the git commit this binary is built from, so `ccworld --version` and the header of
//! each profile run can name the code that produced them. Asks git only; a checkout without
//! git, or a tarball, gets `unknown`.
//!
//! Must not know: what the value is used for.

use std::path::Path;
use std::process::Command;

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
    // HEAD moves on a commit, checkout or reset; the index on a stage. Asking git for the paths
    // makes this right in a linked worktree, where `.git` is a file.
    for path in ["HEAD", "index"] {
        let found = git(&["rev-parse", "--git-path", path]).filter(|p| Path::new(p).exists());
        if let Some(p) = found {
            println!("cargo:rerun-if-changed={p}");
        }
    }
    // A directory is scanned for any change inside it, so an edit to a tracked file that is not
    // staged yet still reruns this script and marks the build dirty.
    for path in ["build.rs", "Cargo.toml", "src"] {
        println!("cargo:rerun-if-changed={path}");
    }
    // `--no-optional-locks` keeps git from rewriting the index while it looks, which would
    // make the index look changed to the next build.
    let build = match git(&["rev-parse", "--short", "HEAD"]) {
        Some(hash) if !hash.is_empty() => {
            let dirty = git(&["--no-optional-locks", "status", "--porcelain"])
                .is_some_and(|status| !status.is_empty());
            if dirty { format!("{hash}-dirty") } else { hash }
        }
        _ => "unknown".to_string(),
    };
    println!("cargo:rustc-env=CCWORLD_BUILD={build}");
}
