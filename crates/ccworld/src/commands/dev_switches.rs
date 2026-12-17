//! The switches of a dev build that every command honours, read once at start from the
//! environment the command was given, so that a measurement can change what the app does
//! without a code change (docs/decisions/0167).
//!
//! Must not know: what the switches change inside the terminal crate.

use std::collections::BTreeMap;

/// Reads the switches: `CCWORLD_REORDER_WINDOW` (1 to 64) sets how many cells the diff looks at
/// to pick the next one of a row to write. Anything else, or no variable, leaves the built-in.
pub(super) fn read(env: &BTreeMap<String, String>) {
    if let Some(n) = window_in(env) {
        ccworld_term::diff::set_reorder_window(n);
    }
}

/// The reorder window the environment asks for, if it asks for a valid one.
fn window_in(env: &BTreeMap<String, String>) -> Option<usize> {
    env.get("CCWORLD_REORDER_WINDOW")
        .and_then(|v| ccworld_term::diff::parse_window(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_of(value: Option<&str>) -> BTreeMap<String, String> {
        value
            .map(|v| ("CCWORLD_REORDER_WINDOW".to_owned(), v.to_owned()))
            .into_iter()
            .collect()
    }

    #[test]
    fn only_a_number_from_1_to_64_is_a_window() {
        let got = |v| window_in(&env_of(v));
        assert_eq!(got(Some("1")), Some(1));
        assert_eq!(got(Some(" 10 ")), Some(10));
        assert_eq!(got(Some("64")), Some(64));
        for bad in ["0", "65", "-1", "four", ""] {
            assert_eq!(got(Some(bad)), None, "{bad}");
        }
        assert_eq!(got(None), None);
    }

    #[test]
    fn reading_the_switch_sets_the_window_the_diff_looks_at() {
        // 10 is the built-in window, so the other tests of this binary see no difference.
        read(&env_of(Some("10")));
        assert_eq!(ccworld_term::diff::asked_reorder_window(), Some(10));
    }
}
