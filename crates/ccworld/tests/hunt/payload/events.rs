//! Lines written into a session's event file by hand: an event no rule answers, padded to an
//! exact length, and the bytes of a line damaged.
//!
//! Must not know: where the file is or how the app reads it.

use super::sid;

/// A complete event line of `total` bytes, newline included (the line's own length when `total`
/// is smaller): event `Probe` for `slot`, stamped `ts`, with its detail padded to fit.
pub(crate) fn padded_line(slot: u8, ts: u64, total: usize) -> Vec<u8> {
    let mut line = format!(
        r#"{{"v":1,"ts":{ts},"event":"Probe","session":"{}","detail":""}}"#,
        sid(slot)
    );
    line.push('\n');
    let pad = total.saturating_sub(line.len());
    let at = line.len() - 3;
    line.insert_str(at, &"a".repeat(pad));
    line.into_bytes()
}

/// `bytes` ended by a newline, so that they never leave a line torn for the next writer.
pub(crate) fn closed(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    if out.last() != Some(&b'\n') {
        out.push(b'\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ccworld::events::MAX_LINE;

    #[test]
    fn a_padded_line_has_exactly_the_length_asked() {
        for total in [MAX_LINE - 1, MAX_LINE, MAX_LINE + 1, 300] {
            let line = padded_line(1, 1_000, total);
            assert_eq!(line.len(), total);
            assert_eq!(line.last(), Some(&b'\n'));
            let text = std::str::from_utf8(&line[..line.len() - 1]).unwrap();
            let v = ccworld_json::parse(text).unwrap();
            assert_eq!(
                v.get("event").and_then(ccworld_json::Value::as_str),
                Some("Probe")
            );
        }
    }

    #[test]
    fn a_length_smaller_than_the_line_gives_the_line() {
        let line = padded_line(0, 5, 1);
        assert!(line.len() > 50);
        assert!(ccworld_json::parse(std::str::from_utf8(&line).unwrap().trim_end()).is_ok());
    }

    #[test]
    fn closing_adds_one_newline_only_when_missing() {
        assert_eq!(closed(b"ab"), b"ab\n");
        assert_eq!(closed(b"ab\n"), b"ab\n");
        assert_eq!(closed(b""), b"\n");
    }
}
