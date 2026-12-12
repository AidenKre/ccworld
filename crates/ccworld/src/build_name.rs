//! How a build is named from git's answers: the short commit, with `-dirty` when the tree had
//! changes, or `unknown` when git gave no commit. A pure function, so `build.rs` and the tests
//! share one rule.
//!
//! Must not know: where git is, how it is run, or what the name is used for.

/// The name of a build. `hash` is what `git rev-parse --short HEAD` printed, `status` what
/// `git status --porcelain` printed; `None` means git did not answer. No commit is `unknown`;
/// a commit whose tree status is unknown is marked dirty, since it cannot be shown clean.
pub fn name(hash: Option<&str>, status: Option<&str>) -> String {
    let Some(hash) = hash.map(str::trim).filter(|h| !h.is_empty()) else {
        return "unknown".to_string();
    };
    let dirty = match status {
        None => true,
        Some(status) => !status.trim().is_empty(),
    };
    if dirty {
        format!("{hash}-dirty")
    } else {
        hash.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::name;

    #[test]
    fn a_commit_with_a_clean_tree_is_named_by_its_hash() {
        assert_eq!(name(Some("c7a4951"), Some("")), "c7a4951");
        assert_eq!(name(Some("c7a4951\n"), Some("\n")), "c7a4951");
    }

    #[test]
    fn a_commit_with_changes_is_marked_dirty() {
        assert_eq!(
            name(Some("c7a4951"), Some(" M src/main.rs\n")),
            "c7a4951-dirty"
        );
        assert_eq!(name(Some("c7a4951"), Some("?? new.txt")), "c7a4951-dirty");
    }

    #[test]
    fn a_commit_whose_status_git_did_not_give_is_dirty() {
        assert_eq!(name(Some("c7a4951"), None), "c7a4951-dirty");
    }

    #[test]
    fn no_commit_is_unknown_whatever_the_status_says() {
        assert_eq!(name(None, None), "unknown");
        assert_eq!(name(None, Some(" M x")), "unknown");
        assert_eq!(name(Some(""), Some("")), "unknown");
        assert_eq!(name(Some("  \n"), None), "unknown");
    }
}
