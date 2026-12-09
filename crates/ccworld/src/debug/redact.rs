//! What may be written to the debug log about a thing, and how a string is made safe to write.
//!
//! The log is the owner's and the repository is public, so a caller passes the short form of a
//! session id, a path or a file, and only the length of any text a person typed or a model
//! wrote.
//!
//! Must not know: where the log goes or what is being logged.

use crate::paths::fnv1a;

/// Characters of a session id that are written.
const SHORT_ID_CHARS: usize = 8;

/// The first 8 characters of a session id: enough to tell sessions apart, too few to name one.
pub fn short_id(id: &str) -> String {
    id.chars().take(SHORT_ID_CHARS).collect()
}

/// `path` with the home directory written as `~`, whole path components only.
pub fn tilde(path: &str, home: &str) -> String {
    let home = home.trim_end_matches('/');
    if home.is_empty() {
        return path.to_string();
    }
    match path.strip_prefix(home) {
        Some("") => "~".to_string(),
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_string(),
    }
}

/// A file named by 8 hex digits of a hash of its path, so lines about one file can be matched
/// without saying what it is called.
pub fn file_id(path: &str) -> String {
    format!("{:016x}", fnv1a(path.as_bytes()))
        .chars()
        .take(8)
        .collect()
}

/// Only how long `text` is, for anything a person typed or a model wrote.
pub fn length_only(text: &str) -> String {
    format!("<{} chars>", text.chars().count())
}

/// `text` with every occurrence of the home directory written as `~`. A home of `/` or of
/// nothing is left alone, because replacing it would damage every path.
pub fn scrub(text: &str, home: &str) -> String {
    let home = home.trim_end_matches('/');
    if home.is_empty() {
        return text.to_string();
    }
    text.replace(home, "~")
}

/// The first `max` characters of `text`, with `...` after them when it was longer.
pub fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut kept: String = text.chars().take(max).collect();
    kept.push_str("...");
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_id_is_cut_to_eight_characters() {
        assert_eq!(short_id("0123456789abcdef"), "01234567");
        assert_eq!(short_id("abc"), "abc");
        assert_eq!(short_id("ééééééééééé"), "éééééééé");
        assert_eq!(short_id(""), "");
    }

    #[test]
    fn the_home_directory_becomes_a_tilde_only_at_a_component_boundary() {
        let home = "/work/ada";
        assert_eq!(tilde("/work/ada", home), "~");
        assert_eq!(tilde("/work/ada/", home), "~/");
        assert_eq!(tilde("/work/ada/proj/a.jsonl", home), "~/proj/a.jsonl");
        assert_eq!(tilde("/work/adam/proj", home), "/work/adam/proj");
        assert_eq!(tilde("/srv/other", home), "/srv/other");
        assert_eq!(tilde("/work/ada/x", "/work/ada/"), "~/x");
        assert_eq!(tilde("/work/ada/x", "/"), "/work/ada/x");
        assert_eq!(tilde("/work/ada/x", ""), "/work/ada/x");
    }

    #[test]
    fn a_file_id_is_eight_hex_digits_that_do_not_hold_the_name() {
        let id = file_id("/work/ada/proj/secret-plan.jsonl");
        assert_eq!(id.len(), 8);
        assert!(id.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(id, file_id("/work/ada/proj/secret-plan.jsonl"));
        assert_ne!(id, file_id("/work/ada/proj/other.jsonl"));
        assert!(!id.contains("secret"));
    }

    #[test]
    fn typed_text_is_reduced_to_its_length() {
        assert_eq!(length_only("fix the login bug"), "<17 chars>");
        assert_eq!(length_only(""), "<0 chars>");
        assert_eq!(length_only("héllo"), "<5 chars>");
    }

    #[test]
    fn every_home_directory_in_a_text_is_replaced() {
        let text = "open /work/ada/a and /work/ada/b";
        assert_eq!(scrub(text, "/work/ada"), "open ~/a and ~/b");
        assert_eq!(scrub(text, "/work/ada/"), "open ~/a and ~/b");
        assert_eq!(scrub(text, "/"), text);
        assert_eq!(scrub(text, ""), text);
    }

    #[test]
    fn a_long_text_is_cut_and_marked() {
        assert_eq!(clip("abcdef", 3), "abc...");
        assert_eq!(clip("abc", 3), "abc");
        assert_eq!(clip("ab", 3), "ab");
        assert_eq!(clip("ééé", 2), "éé...");
    }
}
