//! Tests for the members of record 0090 in the history file: the size a session started at,
//! its repository, and the four numbers a bucket's detail array has no room for. A file
//! saved before them loads with every total unchanged. All on text written by hand.

use super::codec::{decode, encode};
use crate::tokens::{Counts, Detail, History, Ledger, Start};

/// A file as ccworld wrote it before these members: an hour and a day, no `detail`.
const BEFORE: &str = r#"{"version":1,"backfill_done":true,"sessions":{"s1":{"name":"harbour","folder":"alpha","keeper":false,"hours":{"1767322800":[1,2,30,5,1,3,2]},"days":{"20454":[10,20,300,50,2,9,0]}}},"files":{}}
"#;

/// A session with an hour and a day of tokens and every new member.
const AFTER: &str = r#"{"version":1,"backfill_done":true,"sessions":{"s1":{"name":"harbour","folder":"alpha","keeper":false,"hours":{"1767322800":[1,2,30,5,1,3,2]},"days":{"20454":[10,20,300,50,2,9,0]},"detail":{"hours":{"1767322800":[4,0,{}]},"days":{"20454":[0,0,{}]}},"more":{"hours":{"1767322800":[7,3,4,5]},"days":{"20454":[8,0,0,1]}},"repo":"fleet","start":4096}},"files":{}}
"#;

#[test]
fn a_file_saved_before_loads_with_every_total_unchanged_and_no_size() {
    let (history, ledger) = decode(BEFORE).unwrap();
    let s = &history.sessions["s1"];
    assert_eq!(s.hours[&1_767_322_800].counts.output, 5);
    assert_eq!(s.hours[&1_767_322_800].cold, 1);
    assert_eq!(s.days[&20_454].counts.cache_read, 300);
    assert_eq!(s.days[&20_454].counted, 9);
    assert_eq!((s.start, s.repo.as_str()), (Start::Lost, ""));
    assert!(s.hour_detail.is_empty() && s.day_detail.is_empty());
    // Saved again it is the file it was, with the empty detail the previous version added.
    let again = encode(&history, &ledger).unwrap();
    assert!(!again.contains("start") && !again.contains("more") && !again.contains("repo"));
    assert_eq!(decode(&again), Some((history, ledger)));
}

#[test]
fn every_new_member_loads_and_is_saved_as_it_was_with_the_old_arrays_unchanged() {
    let (history, ledger) = decode(AFTER).unwrap();
    let s = &history.sessions["s1"];
    assert_eq!((s.start, s.repo.as_str()), (Start::Known(4096), "fleet"));
    let hour = &s.hour_detail[&1_767_322_800];
    assert_eq!(hour.requests, 4);
    assert_eq!(
        (
            hour.cold_write,
            hour.subagent_input,
            hour.subagent_cache_write,
            hour.subagent_cache_read
        ),
        (7, 3, 4, 5)
    );
    // A day with no detail array gets one from the numbers kept beside it.
    let day = &s.day_detail[&20_454];
    assert_eq!(
        (day.cold_write, day.subagent_cache_read, day.requests),
        (8, 1, 0)
    );
    assert_eq!(encode(&history, &ledger).unwrap(), AFTER);
}

#[test]
fn an_older_writer_keeps_the_arrays_it_knows_the_size_of() {
    let (history, ledger) = decode(AFTER).unwrap();
    let text = encode(&history, &ledger).unwrap();
    // Seven numbers in a tally and three elements in a detail, as before.
    assert!(text.contains(r#""hours":{"1767322800":[1,2,30,5,1,3,2]}"#));
    assert!(
        text.contains(r#""detail":{"hours":{"1767322800":[4,0,{}]},"days":{"20454":[0,0,{}]}}"#)
    );
}

#[test]
fn a_session_with_tokens_and_no_first_reply_yet_keeps_that_across_a_save() {
    let (mut history, ledger) = decode(BEFORE).unwrap();
    history.sessions.get_mut("s1").unwrap().start = Start::Unseen;
    let text = encode(&history, &ledger).unwrap();
    assert!(text.contains(r#""start":false"#), "{text}");
    let (back, _) = decode(&text).unwrap();
    assert_eq!(back.sessions["s1"].start, Start::Unseen);
}

#[test]
fn a_session_with_nothing_counted_and_no_size_loads_as_not_seen() {
    let text = r#"{"version":1,"backfill_done":false,"sessions":{"s1":{"name":"","folder":"","keeper":false,"hours":{},"days":{}}},"files":{}}"#;
    let (history, ledger) = decode(text).unwrap();
    assert_eq!(history.sessions["s1"].start, Start::Unseen);
    assert!(!encode(&history, &ledger).unwrap().contains("start"));
}

#[test]
fn a_number_saved_for_a_bucket_with_no_detail_makes_one() {
    let text = BEFORE.replace(
        r#""days":{"20454":[10,20,300,50,2,9,0]}}"#,
        r#""days":{"20454":[10,20,300,50,2,9,0]},"more":{"hours":{"1767322800":[0,9,0,0]},"days":{}}}"#,
    );
    let (history, _) = decode(&text).unwrap();
    let hour = &history.sessions["s1"].hour_detail[&1_767_322_800];
    assert_eq!(
        *hour,
        Detail {
            subagent_input: 9,
            ..Detail::default()
        }
    );
    assert_eq!(hour.known(), Counts::default());
}

#[test]
fn a_member_of_the_wrong_shape_makes_the_file_damaged() {
    let add = |member: &str| {
        BEFORE.replace(
            r#""days":{"20454":[10,20,300,50,2,9,0]}}"#,
            &format!(r#""days":{{"20454":[10,20,300,50,2,9,0]}},{member}}}"#),
        )
    };
    for bad in [
        r#""start":"big""#,
        r#""repo":7"#,
        r#""more":{"hours":{"1767322800":[1,2,3]},"days":{}}"#,
        r#""more":{"hours":{"x":[1,2,3,4]},"days":{}}"#,
        r#""more":{"hours":{}}"#,
        r#""more":{"days":{}}"#,
        r#""more":{"hours":{"1767322800":[1,2,3,"a"]},"days":{}}"#,
        r#""more":{"hours":[],"days":{}}"#,
        r#""more":{"hours":{"1767322800":7},"days":{}}"#,
    ] {
        assert!(decode(&add(bad)).is_none(), "{bad}");
    }
    assert!(decode(&add(r#""start":null,"repo":"r""#)).is_none());
    assert!(decode(&add(r#""more":{"hours":{},"days":{}}"#)).is_some());
}

#[test]
fn a_history_with_none_of_them_writes_none() {
    let text = encode(&History::default(), &Ledger::default()).unwrap();
    assert!(!text.contains("start") && !text.contains("more"));
}

#[test]
fn tokens_in_hours_only_or_days_only_both_count_as_counted() {
    for (hours, days) in [
        (r#"{"1767322800":[1,2,30,5,1,3,2]}"#, "{}"),
        ("{}", r#"{"20454":[1,2,3,4,0,0,0]}"#),
    ] {
        let text = format!(
            r#"{{"version":1,"backfill_done":false,"sessions":{{"s1":{{"name":"","folder":"","keeper":false,"hours":{hours},"days":{days}}}}},"files":{{}}}}"#
        );
        let (mut history, ledger) = decode(&text).unwrap();
        assert_eq!(history.sessions["s1"].start, Start::Lost, "{text}");
        history.sessions.get_mut("s1").unwrap().start = Start::Unseen;
        let saved = encode(&history, &ledger).unwrap();
        assert!(saved.contains(r#""start":false"#), "{saved}");
    }
}
