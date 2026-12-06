//! Session files that sit beside a slot's own: too big, a directory, locked, mismatched,
//! unreadable ids, valid at exactly the size limit, a link, a twin, and a start time the
//! process table disagrees with. They get pids of their own, so none can be mistaken for a slot.
//!
//! Must not know: where the files go or what the app makes of them.

use ccworld::claude::sessions::MAX_FILE;

use super::sid;

/// The process id of stray `n`.
pub(crate) fn stray_pid(n: u8) -> u32 {
    900 + u32::from(n)
}

/// The id of stray `n`'s session, in the form of the slots' ids but never one of theirs.
pub(crate) fn stray_sid(n: u8) -> String {
    format!("5e55a0a1-7c3b-4d2e-9f00-ffffffffff{n:02}")
}

/// A session file for stray `n` as Claude Code writes it, with the given `pid`, `session` id
/// and start time, padded with spaces after the JSON to `size` bytes when that is more than it
/// takes.
pub(crate) fn file(n: u8, pid: u32, session: &str, started: u64, size: usize) -> String {
    let mut text = format!(
        r#"{{"pid":{pid},"sessionId":"{session}","cwd":"/srv/stray{n}","startedAt":{started},"procStart":"Fri Jan  2 02:59:00 2026","version":"2.1.335","kind":"interactive","name":"stray{n}","status":"idle","updatedAt":{started},"statusUpdatedAt":{started}}}"#
    );
    let pad = size.saturating_sub(text.len());
    text.extend(std::iter::repeat_n(' ', pad));
    text
}

/// The id of the slot's session that a twin file claims for itself.
pub(crate) fn twin_sid(slot: u8) -> String {
    sid(slot % 3)
}

/// The size, in bytes, of the largest session file the app reads.
pub(crate) fn limit() -> usize {
    usize::try_from(MAX_FILE).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ccworld::claude::sessions::parse_session;

    #[test]
    fn a_stray_file_parses_and_is_never_a_slot() {
        let text = file(2, stray_pid(2), &stray_sid(2), 5_000, 0);
        let s = parse_session(&text).unwrap();
        assert_eq!(s.pid, 902);
        assert_eq!(s.session_id, stray_sid(2));
        assert_ne!(s.session_id, sid(2));
        assert_eq!(s.name.as_deref(), Some("stray2"));
    }

    #[test]
    fn padding_lands_on_the_byte_and_never_cuts_the_json() {
        for size in [limit() - 1, limit(), limit() + 1] {
            let text = file(0, 900, &stray_sid(0), 1, size);
            assert_eq!(text.len(), size);
            assert!(parse_session(&text).is_some());
        }
        assert_eq!(limit(), 65_536);
        assert!(file(0, 900, &stray_sid(0), 1, 0).len() < 400);
    }

    #[test]
    fn a_twin_claims_the_id_of_a_slot() {
        assert_eq!(twin_sid(1), sid(1));
        assert_eq!(twin_sid(4), sid(1));
    }
}
