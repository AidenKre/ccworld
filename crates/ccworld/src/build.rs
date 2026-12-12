//! The git commit this binary was built from, named by `build_name`: a short hash, with
//! `-dirty` when the tree had changes, or `unknown` outside a git checkout. `build.rs` sets it
//! at compile time.
//!
//! Must not know: what the value is used for.

/// The build of this binary, as `build.rs` found it.
pub const BUILD: &str = env!("CCWORLD_BUILD");

#[cfg(test)]
mod tests {
    use super::BUILD;
    use std::process::Command;

    #[test]
    fn the_build_is_unknown_exactly_when_git_gives_no_commit_here() {
        let git = Command::new("git")
            .args(["rev-parse", "--short", "HEAD"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output();
        let has_commit = git.is_ok_and(|out| out.status.success());
        if has_commit {
            assert_ne!(BUILD, "unknown");
            let hash = BUILD.strip_suffix("-dirty").unwrap_or(BUILD);
            assert!(
                hash.len() >= 7 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
                "{BUILD}"
            );
        } else {
            assert_eq!(BUILD, "unknown");
        }
    }
}
