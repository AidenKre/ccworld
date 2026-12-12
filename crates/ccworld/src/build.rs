//! The git commit this binary was built from: a short hash, with `-dirty` when the tree had
//! changes, or `unknown` outside a git checkout. `build.rs` sets it at compile time.
//!
//! Must not know: what the value is used for.

/// The build of this binary, as `build.rs` found it.
pub const BUILD: &str = env!("CCWORLD_BUILD");

#[cfg(test)]
mod tests {
    use super::BUILD;

    #[test]
    fn the_build_is_a_short_hash_with_an_optional_dirty_mark_or_unknown() {
        let hash = BUILD.strip_suffix("-dirty").unwrap_or(BUILD);
        let short_hash = hash.len() >= 7 && hash.bytes().all(|b| b.is_ascii_hexdigit());
        assert!(BUILD == "unknown" || short_hash, "{BUILD}");
    }
}
