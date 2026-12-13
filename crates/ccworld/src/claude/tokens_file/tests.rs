//! Tests for the token history file: round trip, restart, damaged and future files, the lock
//! and two writers, all in temporary directories with replies written by hand.

use super::*;
use crate::testutil::TempDir;
use crate::tokens::SmallMap;
use crate::tokens::{
    Counts, Cursor, Label, Position, Reply, SessionHistory, StreamState, Tally, count,
};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::thread;
use std::time::UNIX_EPOCH;

/// 2026-01-02T03:00:00Z.
const H: u64 = 1_767_322_800;

fn uid(dir: &TempDir) -> u32 {
    fs::metadata(dir.path()).unwrap().uid()
}

/// The tokens directory under `tmp`, locked.
fn locked(tmp: &TempDir) -> (PathBuf, Lock) {
    let d = dir(tmp.path());
    let held = lock(&d, uid(tmp), 0).unwrap().unwrap();
    (d, held)
}

fn reply(id: &str, output: u64) -> Reply {
    Reply {
        id: id.to_string(),
        ts_ms: H * 1000,
        counts: Counts {
            input: 1,
            cache_write: 2,
            cache_read: 3,
            output,
        },
        cold: Some(true),
        subagent: false,
        top_up: false,
        cwd_folder: None,
        cwd: None,
        model: None,
    }
}

fn sample() -> (History, Ledger) {
    let tally = Tally {
        counts: Counts {
            input: 1,
            cache_write: 2,
            cache_read: 3,
            output: 4,
        },
        cold: 5,
        counted: 6,
        subagent_output: 7,
    };
    let session = SessionHistory {
        label: Label {
            name: "harbour \"one\"".into(),
            folder: "alpha".into(),
            keeper: true,
        },
        hours: SmallMap::from([(H, tally), (H + 3600, Tally::default())]),
        days: SmallMap::from([(-1, tally), (20_000, tally)]),
        ..SessionHistory::default()
    };
    let history = History {
        sessions: BTreeMap::from([
            ("s1".into(), session),
            ("s2".into(), SessionHistory::default()),
        ]),
        backfill_done: true,
    };
    let cursor = Cursor {
        at: Position {
            ino: 11,
            len: 12,
            mtime_ms: 13,
            offset: 14,
            stream: StreamState {
                first_seen_main: true,
                first_seen_sidechain: false,
            },
            session: "s1".into(),
            started: [crate::tokens::Starter::Task, crate::tokens::Starter::User],
        },
        ids: [0, 1, u64::MAX].into_iter().collect(),
        last_counted: None,
    };
    let side = Cursor {
        at: Position {
            stream: StreamState {
                first_seen_main: false,
                first_seen_sidechain: true,
            },
            ..Position::default()
        },
        ..Cursor::default()
    };
    let cursors = BTreeMap::from([("/t/a.jsonl".into(), cursor), ("/t/b.jsonl".into(), side)]);
    (history, Ledger::from_cursors(cursors))
}

fn total_output(h: &History) -> u64 {
    h.sessions
        .values()
        .flat_map(|s| s.hours.values().chain(s.days.values()))
        .map(|t| t.counts.output)
        .sum()
}

#[test]
fn a_saved_history_loads_as_it_was() {
    let tmp = TempDir::new("tokens-round-trip");
    let (d, held) = locked(&tmp);
    let (history, ledger) = sample();
    let stamp_saved = save(&held, &d, &history, &ledger).unwrap();
    assert_eq!(stamp(&d), Some(stamp_saved));
    let meta = fs::metadata(d.join(FILE)).unwrap();
    assert_eq!(stamp_saved.1, meta.len());
    assert_eq!(stamp_saved.0, meta.ino());
    let modified = meta.modified().unwrap().duration_since(UNIX_EPOCH).unwrap();
    assert_eq!(stamp_saved.2, u64::try_from(modified.as_millis()).unwrap());
    assert_eq!(saved_at_ms(&d), Some(stamp_saved.2));
    assert_eq!(meta.permissions().mode() & 0o777, 0o600);
    assert_eq!(load(&held, &d, 1).unwrap(), Loaded::Ok(history, ledger));
    let text = fs::read_to_string(d.join(FILE)).unwrap();
    assert!(text.contains(r#""ids":["0000000000000000","0000000000000001","ffffffffffffffff"]"#));
    assert!(text.contains(r#""1767322800":[1,2,3,4,5,6,7]"#));
    assert!(text.ends_with("}\n"));
}

#[test]
fn a_missing_file_starts_empty_and_nothing_is_set_aside() {
    let tmp = TempDir::new("tokens-missing");
    let (d, held) = locked(&tmp);
    assert_eq!(load(&held, &d, 1).unwrap(), Loaded::Missing);
    assert_eq!(stamp(&d), None);
    assert_eq!(saved_at_ms(&d), None);
    assert_eq!(fs::read_dir(&d).unwrap().count(), 1);
}

#[test]
fn damaged_and_future_files_are_set_aside_whole() {
    let (history, ledger) = sample();
    let good = codec::encode(&history, &ledger).unwrap();
    let cut = good.len() / 2;
    let cases = [
        String::new(),
        good.get(..cut).unwrap().to_string(),
        "not json".to_string(),
        good.replace(r#""version":1"#, r#""version":2"#),
        good.replace(r#""version":1,"#, ""),
        good.replace("[1,2,3,4,5,6,7]", "[1,2,3,4,5,6]"),
        good.replace("[1,2,3,4,5,6,7]", "[1,2,3,4,5,6,7,8]"),
        good.replace("[1,2,3,4,5,6,7]", "[1,2,3,4,5,6,-7]"),
        good.replace(r#""1767322800":"#, r#""noon":"#),
        good.replace(r#""-1":"#, r#""1.5":"#),
        good.replace("ffffffffffffffff", "not hex"),
        good.replace(r#""ids":["#, r#""ids":[7,"#),
        good.replace(r#""keeper":true"#, r#""keeper":1"#),
        good.replace(r#""backfill_done":true"#, r#""backfill_done":"yes""#),
        good.replace(r#""first":true"#, r#""first":"yes""#),
        good.replace(r#""first_side":true"#, r#""first_side":0"#),
        good.replace(r#""offset":14"#, r#""offset":"14""#),
        good.replace(r#""session":"s1""#, r#""session":1"#),
        good.replace(r#""folder":"alpha""#, r#""folder":null"#),
        good.replace(r#""files":{"#, r#""files":[],"old":{"#),
    ];
    for (n, text) in cases.iter().enumerate() {
        assert_ne!(text, &good, "case {n} changed nothing");
        let tmp = TempDir::new("tokens-damaged");
        let (d, held) = locked(&tmp);
        fs::write(d.join(FILE), text).unwrap();
        let aside = d.join(format!("{BAD}42"));
        assert_eq!(
            load(&held, &d, 42).unwrap(),
            Loaded::SetAside(aside.clone()),
            "case {n}"
        );
        assert_eq!(fs::read_to_string(&aside).unwrap(), *text);
        assert_eq!(load(&held, &d, 43).unwrap(), Loaded::Missing);
    }
}

#[test]
fn unknown_fields_are_ignored() {
    let (history, ledger) = sample();
    let text = codec::encode(&history, &ledger)
        .unwrap()
        .replace(r#"{"version":1,"#, r#"{"later":[{}],"version":1,"#)
        .replace(r#""keeper":true"#, r#""keeper":true,"colour":"red""#);
    assert_eq!(codec::decode(&text), Some((history, ledger)));
}

#[test]
fn a_file_over_the_cap_is_set_aside() {
    let tmp = TempDir::new("tokens-big");
    let (d, held) = locked(&tmp);
    let file = File::create(d.join(FILE)).unwrap();
    file.set_len(MAX_FILE + 1).unwrap();
    assert!(matches!(load(&held, &d, 5).unwrap(), Loaded::SetAside(_)));
}

#[test]
fn only_the_newest_three_set_aside_files_are_kept() {
    let tmp = TempDir::new("tokens-prune");
    let (d, held) = locked(&tmp);
    fs::write(d.join("history.json.bad-x"), "").unwrap();
    for ms in [9, 10, 8, 11, 7] {
        fs::write(d.join(FILE), "damaged").unwrap();
        load(&held, &d, ms).unwrap();
    }
    let mut names: Vec<String> = fs::read_dir(&d)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    let want = [
        "history.json.bad-10",
        "history.json.bad-11",
        "history.json.bad-9",
        "history.json.bad-x",
        "lock",
    ];
    assert_eq!(names, want);
}

#[test]
fn a_path_that_is_not_utf8_fails_the_save_and_keeps_the_old_file() {
    use std::os::unix::ffi::OsStrExt;
    let tmp = TempDir::new("tokens-utf8");
    let (d, held) = locked(&tmp);
    let (history, ledger) = sample();
    save(&held, &d, &history, &ledger).unwrap();
    let mut cursors = ledger.cursors().clone();
    let odd = PathBuf::from(std::ffi::OsStr::from_bytes(b"/t/\xff.jsonl"));
    cursors.insert(odd, Cursor::default());
    let err = save(
        &held,
        &d,
        &History::default(),
        &Ledger::from_cursors(cursors),
    )
    .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidData);
    assert_eq!(load(&held, &d, 1).unwrap(), Loaded::Ok(history, ledger));
}

#[test]
fn the_lock_is_held_until_dropped_and_a_wait_gives_up() {
    let tmp = TempDir::new("tokens-lock");
    let d = dir(tmp.path());
    assert_eq!(d, tmp.path().join("tokens"));
    let first = lock(&d, uid(&tmp), 0).unwrap();
    assert!(first.is_some());
    assert!(lock(&d, uid(&tmp), 0).unwrap().is_none());
    let start = Instant::now();
    assert!(lock(&d, uid(&tmp), 50).unwrap().is_none());
    assert!(start.elapsed() >= Duration::from_millis(50));
    drop(first);
    assert!(lock(&d, uid(&tmp), 0).unwrap().is_some());
    let mode = fs::metadata(d.join(LOCK)).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert!(lock(&d, uid(&tmp) + 1, 0).is_err());
}

/// A child forked by another test holds a copy of every descriptor until it execs, and the
/// lock belongs to the open file description that copy shares (issue #271).
#[test]
fn dropping_the_lock_releases_it_while_a_copy_of_its_file_is_still_open() {
    let tmp = TempDir::new("tokens-lock-copy");
    let d = dir(tmp.path());
    let first = lock(&d, uid(&tmp), 0).unwrap().unwrap();
    let copy = first.file.try_clone().unwrap();
    drop(first);
    assert!(lock(&d, uid(&tmp), 0).unwrap().is_some());
    drop(copy);
}

#[test]
fn a_restart_mid_file_counts_nothing_twice() {
    let tmp = TempDir::new("tokens-restart");
    let file = Path::new("/t/a.jsonl");
    let ids = ["msg_01", "msg_02", "msg_03", "msg_04"];
    for cut in 0..=ids.len() {
        let (d, held) = locked(&tmp);
        fs::remove_file(d.join(FILE)).ok();
        let (mut h, mut l) = (History::default(), Ledger::default());
        for id in &ids[..cut] {
            count(&mut h, &mut l, file, "s1", &reply(id, 1));
        }
        l.position(file).offset = u64::try_from(cut).unwrap();
        save(&held, &d, &h, &l).unwrap();
        drop(held);
        let (d, held) = locked(&tmp);
        let Loaded::Ok(mut h, mut l) = load(&held, &d, 1).unwrap() else {
            panic!("cut {cut}: not loaded");
        };
        let from = usize::try_from(l.position(file).offset).unwrap();
        assert_eq!(from, cut);
        // The reply cut across is read again in full, as a resumed reader gives it.
        for id in &ids[from.saturating_sub(1)..] {
            count(&mut h, &mut l, file, "s1", &reply(id, 1));
        }
        assert_eq!(total_output(&h), 4, "cut {cut}");
        assert_eq!(h.sessions["s1"].hours[&H].counted, 4);
    }
}

#[test]
fn two_writers_count_every_reply_once() {
    let tmp = Arc::new(TempDir::new("tokens-writers"));
    let rounds = 25;
    let writers: Vec<_> = ["a", "b"]
        .into_iter()
        .map(|name| {
            let tmp = Arc::clone(&tmp);
            thread::spawn(move || {
                let d = dir(tmp.path());
                let file = PathBuf::from(format!("/t/{name}.jsonl"));
                for i in 0..rounds {
                    let held = lock(&d, uid(&tmp), 10_000).unwrap().unwrap();
                    let (mut h, mut l) = match load(&held, &d, 1).unwrap() {
                        Loaded::Ok(h, l) => (h, l),
                        Loaded::Missing => (History::default(), Ledger::default()),
                        Loaded::SetAside(p) => panic!("set aside {}", p.display()),
                    };
                    count(
                        &mut h,
                        &mut l,
                        &file,
                        "s1",
                        &reply(&format!("shared_{i}"), 1),
                    );
                    count(
                        &mut h,
                        &mut l,
                        &file,
                        "s1",
                        &reply(&format!("{name}_{i}"), 1),
                    );
                    save(&held, &d, &h, &l).unwrap();
                }
            })
        })
        .collect();
    for w in writers {
        w.join().unwrap();
    }
    let (d, held) = locked(&tmp);
    let Loaded::Ok(h, l) = load(&held, &d, 1).unwrap() else {
        panic!("not loaded");
    };
    assert_eq!(total_output(&h), 3 * rounds);
    assert_eq!(l.cursors().len(), 2);
    assert!(l.cursors().values().all(|c| c.ids.len() == 50));
}

#[test]
fn a_save_over_the_cap_writes_nothing_and_keeps_the_old_file() {
    let tmp = TempDir::new("tokens-cap");
    let (d, held) = locked(&tmp);
    let (history, ledger) = sample();
    save(&held, &d, &history, &ledger).unwrap();
    let before = stamp(&d).unwrap();
    let size = before.1;
    let err = save_capped(&held, &d, &history, &ledger, size - 1).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::FileTooLarge);
    assert_eq!(stamp(&d), Some(before));
    assert_eq!(
        load(&held, &d, 1).unwrap(),
        Loaded::Ok(history.clone(), ledger.clone())
    );
    // Exactly the cap is still written.
    assert!(save_capped(&held, &d, &history, &ledger, size).is_ok());
}

#[test]
fn a_huge_wait_is_clamped_instead_of_overflowing_the_deadline() {
    let tmp = TempDir::new("tokens-wait");
    let d = dir(tmp.path());
    assert!(lock(&d, uid(&tmp), u64::MAX).unwrap().is_some());
}

#[test]
fn a_saved_history_is_read_without_the_lock_and_a_bad_one_is_left_alone() {
    let tmp = TempDir::new("tf-saved");
    let (dir, held) = locked(&tmp);
    assert!(read_saved(&dir).is_none(), "no file yet");
    let (history, ledger) = sample();
    save(&held, &dir, &history, &ledger).unwrap();
    // The lock is still held, as by a worker in the middle of a pass.
    assert_eq!(read_saved(&dir), Some(history));
    fs::write(dir.join(FILE), "{not json").unwrap();
    assert!(read_saved(&dir).is_none());
    assert_eq!(fs::read_to_string(dir.join(FILE)).unwrap(), "{not json");
    assert!(!dir.read_dir().unwrap().any(|e| {
        e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("history.json.bad")
    }));
}
