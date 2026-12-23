//! Tests for what a bucket holds beside its tally: the request count, the compactions and the
//! split by model, each counted once however often it is read, and kept by a fold. On lines
//! written by hand.

use super::*;
use crate::claude::transcript::usage::{ReplyReader, compaction};

/// 2026-01-02T03:00:00Z, the start of an hour.
const H: u64 = 1_767_322_800;

fn counts(input: u64, cache_write: u64, cache_read: u64, output: u64) -> Counts {
    Counts {
        input,
        cache_write,
        cache_read,
        output,
    }
}

/// An `assistant` line of reply `id` at 03:`min`:05 on 2026-01-02, naming `model` unless it
/// is empty.
fn assistant(id: &str, model: &str, min: u64, output: u64) -> String {
    let model = if model.is_empty() {
        String::new()
    } else {
        format!(r#""model":"{model}","#)
    };
    format!(
        r#"{{"type":"assistant","timestamp":"2026-01-02T03:{min:02}:05.000Z","message":{{"id":"{id}",{model}"usage":{{"input_tokens":1,"cache_creation_input_tokens":2,"cache_read_input_tokens":30,"output_tokens":{output}}}}}}}"#
    )
}

/// A compaction mark of the shape `claude::transcript` reads, at `time`.
fn boundary(time: &str, pre: u64) -> String {
    format!(
        r#"{{"type":"system","subtype":"compact_boundary","content":"Conversation compacted","timestamp":"{time}","uuid":"c1","compactMetadata":{{"trigger":"auto","preTokens":{pre}}}}}"#
    )
}

/// Reads `lines` of `file` into `h` and `l` from the start, as the collector does.
fn read(h: &mut History, l: &mut Ledger, file: &str, lines: &[String]) {
    let file = Path::new(file);
    let mut reader = ReplyReader::new(false, StreamState::default());
    for line in lines {
        if let Some(r) = reader.line(line) {
            count(h, l, file, "s1", &r);
        } else if let Some(mark) = compaction(line) {
            count_compaction(h, l, file, "s1", &mark);
        }
    }
}

fn detail(h: &History) -> Detail {
    let mut sum = Detail::default();
    for s in h.sessions.values() {
        s.hour_detail
            .values()
            .chain(s.day_detail.values())
            .for_each(|d| sum.add(d));
    }
    sum
}

#[test]
fn two_models_in_one_session_are_split_and_what_names_none_is_left_over() {
    let (mut h, mut l) = (History::default(), Ledger::default());
    let lines = [
        assistant("msg_1", "claude-alpha", 4, 5),
        assistant("msg_2", "claude-beta", 5, 7),
        assistant("msg_3", "claude-alpha", 6, 11),
        assistant("msg_4", "", 7, 13),
    ];
    read(&mut h, &mut l, "/t/a.jsonl", &lines);
    let s = &h.sessions["s1"];
    let d = &s.hour_detail[&H];
    assert_eq!(
        d.models,
        SmallMap::from([
            ("claude-alpha".to_owned(), counts(2, 4, 60, 16)),
            ("claude-beta".to_owned(), counts(1, 2, 30, 7)),
        ])
    );
    assert_eq!(d.known(), counts(3, 6, 90, 23));
    assert_eq!(s.hours[&H].counts, counts(4, 8, 120, 36));
    assert_eq!(d.requests, 4);
}

#[test]
fn a_reply_read_twice_or_topped_up_is_one_request_and_its_top_up_keeps_its_model() {
    let (mut h, mut l) = (History::default(), Ledger::default());
    let lines = [
        assistant("msg_1", "claude-alpha", 4, 5),
        assistant("msg_1", "claude-alpha", 4, 9),
        assistant("msg_2", "claude-alpha", 5, 1),
    ];
    read(&mut h, &mut l, "/t/a.jsonl", &lines);
    read(&mut h, &mut l, "/t/a.jsonl", &lines);
    read(&mut h, &mut l, "/t/copy.jsonl", &lines);
    let d = &h.sessions["s1"].hour_detail[&H];
    assert_eq!(d.requests, 2);
    assert_eq!(d.models["claude-alpha"], counts(2, 4, 60, 10));
    assert_eq!(h.sessions["s1"].hours[&H].counts, counts(2, 4, 60, 10));
}

#[test]
fn a_compaction_counts_once_however_many_files_hold_it() {
    let (mut h, mut l) = (History::default(), Ledger::default());
    let first = boundary("2026-01-02T03:10:00.000Z", 150_000);
    let lines = [
        assistant("msg_1", "claude-alpha", 4, 5),
        first.clone(),
        assistant("msg_1", "claude-alpha", 4, 9),
    ];
    read(&mut h, &mut l, "/t/a.jsonl", &lines);
    read(
        &mut h,
        &mut l,
        "/t/fork.jsonl",
        std::slice::from_ref(&first),
    );
    read(&mut h, &mut l, "/t/a.jsonl", &[first]);
    assert_eq!(detail(&h).compactions, 1);
    // A compaction between a reply and its top-up leaves the top-up counted.
    assert_eq!(h.sessions["s1"].hours[&H].counts.output, 9);
    let later = boundary("2026-01-02T04:10:00.000Z", 150_000);
    read(&mut h, &mut l, "/t/a.jsonl", &[later]);
    let s = &h.sessions["s1"];
    assert_eq!(s.hour_detail[&(H + 3600)].compactions, 1);
    assert!(!s.hours.contains_key(&(H + 3600)));
    assert_eq!(detail(&h).compactions, 2);
}

#[test]
fn a_compaction_is_forgotten_with_the_last_file_that_held_it() {
    let (mut h, mut l) = (History::default(), Ledger::default());
    let mark = boundary("2026-01-02T03:10:00.000Z", 9);
    read(&mut h, &mut l, "/t/a.jsonl", std::slice::from_ref(&mark));
    l.forget_missing(&BTreeSet::new());
    read(&mut h, &mut l, "/t/b.jsonl", &[mark]);
    assert_eq!(detail(&h).compactions, 2);
}

#[test]
fn a_fold_moves_the_detail_with_its_hour_and_adds_to_the_day() {
    let (mut h, mut l) = (History::default(), Ledger::default());
    read(
        &mut h,
        &mut l,
        "/t/a.jsonl",
        &[
            assistant("msg_1", "claude-alpha", 4, 5),
            boundary("2026-01-02T05:10:00.000Z", 9),
        ],
    );
    let day = i64::try_from(H / 86_400).unwrap();
    let held = Detail {
        requests: 3,
        compactions: 1,
        models: SmallMap::from([("claude-alpha".to_owned(), counts(0, 0, 0, 2))]),
        ..Detail::default()
    };
    let s = h.sessions.get_mut("s1").unwrap();
    s.day_detail.insert(day, held);
    assert!(h.fold(H + 40 * 86_400, &|_| 0));
    let s = &h.sessions["s1"];
    assert!(s.hour_detail.is_empty());
    assert_eq!(
        s.day_detail[&day],
        Detail {
            requests: 4,
            compactions: 2,
            models: SmallMap::from([("claude-alpha".to_owned(), counts(1, 2, 30, 7))]),
            ..Detail::default()
        }
    );
}

#[test]
fn details_add_and_stop_at_the_largest_number() {
    let mut a = Detail {
        requests: u64::MAX,
        compactions: 1,
        models: SmallMap::from([("m".to_owned(), counts(1, 1, 1, u64::MAX))]),
        ..Detail::default()
    };
    let b = Detail {
        requests: 1,
        compactions: 2,
        models: SmallMap::from([
            ("m".to_owned(), counts(1, 2, 3, 4)),
            ("n".to_owned(), counts(5, 0, 0, 0)),
        ]),
        ..Detail::default()
    };
    a.add(&b);
    assert_eq!(a.requests, u64::MAX);
    assert_eq!(a.compactions, 3);
    assert_eq!(a.models["m"], counts(2, 3, 4, u64::MAX));
    assert_eq!(a.known(), counts(7, 3, 4, u64::MAX));
}

#[test]
fn a_copy_without_detail_keeps_everything_else() {
    let mut h = History {
        backfill_done: true,
        ..History::default()
    };
    let mut reader = ReplyReader::new(false, StreamState::default());
    h.add(
        "s1",
        &reader.line(&assistant("m1", "claude-a", 5, 7)).unwrap(),
    );
    h.add_compaction(
        "s1",
        &compaction(&boundary("2026-01-02T03:06:00.000Z", 9)).unwrap(),
    );
    h.label(
        "s1",
        &Label {
            name: "harbour".to_owned(),
            folder: "alpha".to_owned(),
            keeper: true,
        },
    );
    let s = h.sessions.get_mut("s1").unwrap();
    s.days.insert(20_000, Tally::default());
    s.day_detail.insert(20_000, Detail::default());
    let copy = h.without_detail();
    let (kept, held) = (&copy.sessions["s1"], &h.sessions["s1"]);
    assert!(kept.hour_detail.is_empty() && kept.day_detail.is_empty());
    assert!(!held.hour_detail.is_empty() && !held.day_detail.is_empty());
    assert_eq!(
        (&kept.label, &kept.hours, &kept.days),
        (&held.label, &held.hours, &held.days)
    );
    assert_eq!(kept.hours[&H].counts, counts(1, 2, 30, 7));
    assert!(copy.backfill_done);
    assert_eq!(copy.sessions.len(), 1);
    assert!(!History::default().without_detail().backfill_done);
}
