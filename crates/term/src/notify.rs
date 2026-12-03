//! OSC 99 notification bytes; the id character set is checked here.
//!
//! Must not know: sessions.

use crate::Notification;
use std::io;

/// The most bytes kitty accepts in one OSC 99 payload.
const MAX_PAYLOAD: usize = 2048;

/// The escape bytes that show `n` as a desktop notification: the title chunk, then the body
/// chunk. Clicking it reports back with the id and does not raise the window; it stays quiet
/// while ccworld's window has focus, and plays no sound. Title and body pass through `clean`
/// with kitty's payload limit.
///
/// Fails with `ErrorKind::InvalidInput` when the id is empty or holds a character outside
/// `[A-Za-z0-9_-]`; such an id could end the escape early.
pub fn notification_bytes(n: &Notification) -> io::Result<Vec<u8>> {
    let id = &n.id;
    let valid = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-';
    if id.is_empty() || !id.bytes().all(valid) {
        let words = format!("notification id {id:?} is not one or more of [A-Za-z0-9_-]");
        return Err(io::Error::new(io::ErrorKind::InvalidInput, words));
    }
    let title = clean(&n.title, MAX_PAYLOAD);
    let body = clean(&n.body, MAX_PAYLOAD);
    // s= is base64 for "silent"; d=0 says the body chunk follows.
    let text = format!(
        "\x1b]99;i={id}:d=0:p=title:a=-focus,report:o=unfocused:s=c2lsZW50;{title}\x1b\\\
         \x1b]99;i={id}:d=1:p=body;{body}\x1b\\"
    );
    Ok(text.into_bytes())
}

/// `text` with every control character (C0, DEL and C1) replaced by U+FFFD, cut after the
/// last whole character that fits in `max_bytes`.
pub fn clean(text: &str, max_bytes: usize) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        let ch = if ch.is_control() { '\u{FFFD}' } else { ch };
        if out.len() + ch.len_utf8() > max_bytes {
            break;
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{clean, notification_bytes};
    use crate::Notification;
    use std::io;

    fn note(id: &str, title: &str, body: &str) -> Notification {
        let (id, title, body) = (id.to_string(), title.to_string(), body.to_string());
        Notification { id, title, body }
    }

    #[test]
    fn notification_bytes_are_exact() {
        let bytes = notification_bytes(&note("s-1_A", "Ship waits", "needs a yes; now")).unwrap();
        let want = "\x1b]99;i=s-1_A:d=0:p=title:a=-focus,report:o=unfocused:s=c2lsZW50;\
                    Ship waits\x1b\\\x1b]99;i=s-1_A:d=1:p=body;needs a yes; now\x1b\\";
        assert_eq!(String::from_utf8(bytes).unwrap(), want);
    }

    #[test]
    fn control_characters_in_title_and_body_become_replacement_characters() {
        let n = note("a", "x\x1by\x07z\nw\u{9b}v\u{7f}", "b\x1b]0;evil\x07");
        let text = String::from_utf8(notification_bytes(&n).unwrap()).unwrap();
        assert!(
            text.contains(";x\u{FFFD}y\u{FFFD}z\u{FFFD}w\u{FFFD}v\u{FFFD}\x1b\\"),
            "{text:?}"
        );
        assert!(
            text.ends_with(";b\u{FFFD}]0;evil\u{FFFD}\x1b\\"),
            "{text:?}"
        );
        assert_eq!(text.matches('\x1b').count(), 4);
        assert!(!text.contains('\x07') && !text.contains('\n') && !text.contains('\u{9b}'));
    }

    #[test]
    fn a_3000_byte_body_is_cut_on_a_char_boundary_within_2048_bytes() {
        let body = "€".repeat(1000);
        let bytes = notification_bytes(&note("a", "t", &body)).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        let sent = text
            .rsplit_once("p=body;")
            .unwrap()
            .1
            .strip_suffix("\x1b\\")
            .unwrap();
        assert_eq!(sent, "€".repeat(682));
    }

    #[test]
    fn payloads_of_exactly_2048_bytes_are_kept_and_2049_are_cut() {
        let at = "t".repeat(2048);
        let over = "b".repeat(2049);
        let bytes = notification_bytes(&note("a", &at, &over)).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains(&format!(";{at}\x1b\\")));
        assert!(text.ends_with(&format!(";{}\x1b\\", "b".repeat(2048))));
    }

    #[test]
    fn an_invalid_id_is_rejected_and_nothing_is_produced() {
        for id in ["", "a:b", "a;b", "a b", "é", "a\x1b", "a=b"] {
            let err = notification_bytes(&note(id, "t", "b")).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput, "id {id:?}");
        }
    }

    #[test]
    fn every_allowed_id_character_is_accepted() {
        let id = "azAZ09_-";
        let text = String::from_utf8(notification_bytes(&note(id, "", "")).unwrap()).unwrap();
        assert!(text.starts_with("\x1b]99;i=azAZ09_-:d=0:"), "{text:?}");
    }

    #[test]
    fn clean_keeps_whole_characters_up_to_the_limit() {
        assert_eq!(clean("abc", 2), "ab");
        assert_eq!(clean("abc", 3), "abc");
        assert_eq!(clean("abc", 4), "abc");
        assert_eq!(clean("aé", 2), "a");
        assert_eq!(clean("aé", 3), "aé");
        assert_eq!(clean("abc", 0), "");
    }

    #[test]
    fn clean_counts_the_replacement_character_as_three_bytes() {
        assert_eq!(clean("\x1b", 2), "");
        assert_eq!(clean("\x1b", 3), "\u{FFFD}");
        assert_eq!(clean("\t\r", 6), "\u{FFFD}\u{FFFD}");
    }

    #[test]
    fn clean_leaves_ordinary_text_alone() {
        assert_eq!(clean("Grüße, 船 ⚓", 100), "Grüße, 船 ⚓");
    }
}
