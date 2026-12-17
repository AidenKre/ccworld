//! The bytes a save writes, spelled out: a history file read by any ccworld, so how it is
//! produced may change and what it holds may not.

use super::{IDS_PER_WRITE, put_id, put_ids};
use crate::claude::tokens_file::{Loaded, Lock, dir, load, lock, save, save_capped};
use crate::testutil::TempDir;
use crate::tokens::SmallMap;
use crate::tokens::{Cursor, Position, SessionHistory, Start, Starter, StreamState, Tally};
use crate::tokens::{History, Ledger};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

fn locked(tmp: &TempDir) -> (PathBuf, Lock) {
    let d = dir(tmp.path());
    let uid = fs::metadata(tmp.path()).unwrap().uid();
    let held = lock(&d, uid, 0).unwrap().unwrap();
    (d, held)
}

fn cursor(session: &str, ids: &[u64], started: [Starter; 2]) -> Cursor {
    Cursor {
        at: Position {
            ino: 1,
            len: 2,
            mtime_ms: 3,
            offset: 4,
            stream: StreamState {
                first_seen_main: true,
                first_seen_sidechain: false,
            },
            started,
            session: session.to_string(),
        },
        ids: ids.iter().copied().collect(),
        last_counted: None,
    }
}

/// Two sessions and three files: one whose path needs escaping, one with starters, one with no
/// ids, and ids given out of order and twice over.
fn two_sessions() -> (History, Ledger) {
    let mut history = History {
        backfill_done: true,
        ..History::default()
    };
    for name in ["a", "b"] {
        let session = SessionHistory {
            hours: SmallMap::from([(7200, Tally::default())]),
            start: Start::Lost,
            ..SessionHistory::default()
        };
        history.sessions.insert(name.to_string(), session);
    }
    let other = [Starter::Other; 2];
    let cursors = BTreeMap::from([
        (
            PathBuf::from("/p/\"q\"\n\u{e9}.jsonl"),
            cursor("a", &[u64::MAX, 0, 0xab, 0], other),
        ),
        (
            PathBuf::from("/p/s.jsonl"),
            cursor("b", &[5], [Starter::User, Starter::Task]),
        ),
        (PathBuf::from("/p/z.jsonl"), cursor("b", &[], other)),
    ]);
    (history, Ledger::from_cursors(cursors))
}

const SESSION: &str = "{\"name\":\"\",\"folder\":\"\",\"keeper\":false,\
\"hours\":{\"7200\":[0,0,0,0,0,0,0]},\"days\":{},\"detail\":{\"hours\":{},\"days\":{}}}";

const AT: &str =
    "{\"ino\":1,\"len\":2,\"mtime\":3,\"offset\":4,\"first\":true,\"first_side\":false,";

fn expected() -> String {
    format!(
        "{{\"version\":1,\"backfill_done\":true,\
\"sessions\":{{\"a\":{SESSION},\"b\":{SESSION}}},\"files\":{{\
\"/p/\\\"q\\\"\\n\u{e9}.jsonl\":{AT}\"session\":\"a\",\
\"ids\":[\"0000000000000000\",\"00000000000000ab\",\"ffffffffffffffff\"]}},\
\"/p/s.jsonl\":{AT}\"session\":\"b\",\"ids\":[\"0000000000000005\"],\
\"started\":[\"user\",\"task\"]}},\
\"/p/z.jsonl\":{AT}\"session\":\"b\",\"ids\":[]}}}}}}\n"
    )
}

#[test]
fn an_id_is_quoted_as_sixteen_hex_digits() {
    let spread = (1..1000u64).map(|n| n.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let picked = [0, 1, 0xab, u64::MAX, 0x0123_4567_89ab_cdef];
    let mut buf = [0; 19];
    for id in picked.into_iter().chain(spread) {
        let quoted = format!("\"{id:016x}\"");
        assert_eq!(put_id(&mut buf, id, false), quoted.as_bytes());
        assert_eq!(put_id(&mut buf, id, true), format!(",{quoted}").as_bytes());
    }
}

#[test]
fn a_save_writes_these_bytes() {
    let tmp = TempDir::new("tokens-bytes");
    let (d, held) = locked(&tmp);
    let (history, ledger) = two_sessions();
    let stamp = save(&held, &d, &history, &ledger).unwrap();
    let text = fs::read_to_string(d.join("history.json")).unwrap();
    assert_eq!(text, expected());
    assert_eq!(stamp.1, text.len() as u64);
    assert_eq!(load(&held, &d, 1).unwrap(), Loaded::Ok(history, ledger));
}

#[test]
fn an_empty_history_saves_these_bytes() {
    let tmp = TempDir::new("tokens-empty-bytes");
    let (d, held) = locked(&tmp);
    save(&held, &d, &History::default(), &Ledger::default()).unwrap();
    assert_eq!(
        fs::read_to_string(d.join("history.json")).unwrap(),
        "{\"version\":1,\"backfill_done\":false,\"sessions\":{},\"files\":{}}\n"
    );
}

#[test]
fn a_save_over_the_cap_leaves_no_temporary_file() {
    let tmp = TempDir::new("tokens-cap-temp");
    let (d, held) = locked(&tmp);
    let (history, ledger) = two_sessions();
    let size = u64::try_from(expected().len()).unwrap();
    for cap in [0, size / 2, size - 1] {
        let err = save_capped(&held, &d, &history, &ledger, cap).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::FileTooLarge, "cap {cap}");
        let left: Vec<_> = fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, ["lock"], "cap {cap}");
    }
    save_capped(&held, &d, &history, &ledger, size).unwrap();
    assert_eq!(
        fs::read_to_string(d.join("history.json")).unwrap(),
        expected()
    );
}

/// Counts what is written to it and how many calls the writes took.
#[derive(Default)]
struct Calls {
    bytes: Vec<u8>,
    calls: usize,
}

impl Write for Calls {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.bytes.extend_from_slice(bytes);
        self.calls += 1;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn ids_are_written_as_a_comma_separated_list_a_chunk_to_a_call() {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let per = IDS_PER_WRITE;
    for n in [0, 1, 2, per - 1, per, per + 1, 2 * per, 2 * per + 5] {
        let ids: Vec<u64> = (0..n).map(|_| next()).collect();
        let (mut out, mut chunk) = (Calls::default(), Vec::new());
        put_ids(&ids, &mut out, &mut chunk).unwrap();
        let want: Vec<String> = ids.iter().map(|id| format!("\"{id:016x}\"")).collect();
        assert_eq!(
            String::from_utf8(out.bytes).unwrap(),
            want.join(","),
            "{n} ids"
        );
        assert_eq!(out.calls, n.div_ceil(per), "{n} ids");
    }
}

#[test]
fn ids_fail_with_the_writer_that_fails() {
    struct Full;
    impl Write for Full {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(ErrorKind::FileTooLarge.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let err = put_ids(&[1, 2], &mut Full, &mut Vec::new()).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::FileTooLarge);
}
