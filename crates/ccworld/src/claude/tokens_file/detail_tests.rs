//! Tests for the `detail` of the history file: a file saved before it was kept loads with
//! nothing lost, one saved with it loads as it was, and a detail of the wrong shape is damage.
//! All on text written by hand.

use super::codec::{decode, encode};
use crate::tokens::{Counts, Detail, History, Ledger};
use std::collections::BTreeMap;

/// A version 1 file as ccworld wrote it before the detail was kept: one session with an hour
/// and a day, one file with two ids.
const OLD: &str = r#"{"version":1,"backfill_done":true,"sessions":{"s1":{"name":"harbour","folder":"alpha","keeper":false,"hours":{"1767322800":[1,2,30,5,1,3,2]},"days":{"20454":[10,20,300,50,2,9,0]}}},"files":{"/t/a.jsonl":{"ino":7,"len":900,"mtime":1767323045000,"offset":900,"first":true,"first_side":false,"session":"s1","ids":["00000000000000aa","00000000000000bb"]}}}
"#;

fn counts(input: u64, cache_write: u64, cache_read: u64, output: u64) -> Counts {
    Counts {
        input,
        cache_write,
        cache_read,
        output,
    }
}

/// `OLD` with a detail for its hour that names one model and a day with a compaction only.
fn with_detail() -> (History, Ledger) {
    let (mut history, ledger) = decode(OLD).unwrap();
    let s = history.sessions.get_mut("s1").unwrap();
    s.hour_detail.insert(
        1_767_322_800,
        Detail {
            requests: 4,
            compactions: 0,
            models: BTreeMap::from([("claude-alpha".to_owned(), counts(1, 2, 20, 4))]),
            ..Detail::default()
        },
    );
    s.day_detail.insert(
        20_453,
        Detail {
            compactions: 1,
            ..Detail::default()
        },
    );
    (history, ledger)
}

#[test]
fn a_file_saved_before_the_detail_loads_with_nothing_lost() {
    let (history, ledger) = decode(OLD).unwrap();
    let s = &history.sessions["s1"];
    assert_eq!(s.hours[&1_767_322_800].counts, counts(1, 2, 30, 5));
    assert_eq!(s.hours[&1_767_322_800].cold, 1);
    assert_eq!(s.hours[&1_767_322_800].counted, 3);
    assert_eq!(s.hours[&1_767_322_800].subagent_output, 2);
    assert_eq!(s.days[&20_454].counts, counts(10, 20, 300, 50));
    assert!(s.hour_detail.is_empty() && s.day_detail.is_empty());
    assert_eq!(ledger.cursors().len(), 1);
    assert!(ledger.seen(0xaa) && ledger.seen(0xbb));
    // Saved again, the old parts are written as they were and the detail beside them is empty.
    let again = encode(&history, &ledger).unwrap();
    let old_parts = OLD.replace(
        r#""days":{"20454":[10,20,300,50,2,9,0]}}"#,
        r#""days":{"20454":[10,20,300,50,2,9,0]},"detail":{"hours":{},"days":{}}}"#,
    );
    assert_eq!(again, old_parts);
    assert_eq!(decode(&again), Some((history, ledger)));
}

#[test]
fn a_detail_is_saved_beside_the_tallies_and_loads_as_it_was() {
    let (history, ledger) = with_detail();
    let text = encode(&history, &ledger).unwrap();
    assert!(text.contains(
        r#""detail":{"hours":{"1767322800":[4,0,{"claude-alpha":[1,2,20,4]}]},"days":{"20453":[0,1,{}]}}"#
    ));
    // The tallies keep their seven numbers, so a ccworld that does not know the detail reads
    // the file and ignores it.
    assert!(text.contains(r#""hours":{"1767322800":[1,2,30,5,1,3,2]}"#));
    assert_eq!(decode(&text), Some((history, ledger)));
}

#[test]
fn a_detail_of_the_wrong_shape_makes_the_file_damaged() {
    let (history, ledger) = with_detail();
    let good = encode(&history, &ledger).unwrap();
    let cases = [
        good.replace(r#""detail":{"hours":"#, r#""detail":{"hour":"#),
        good.replace(r#","days":{"20453":"#, r#","day":{"20453":"#),
        good.replace(r#""detail":{"#, r#""detail":[],"x":{"#),
        good.replace("[4,0,{", "[4,{"),
        good.replace("[4,0,{", "[4,0,0,{"),
        good.replace("[4,0,{", "[-4,0,{"),
        good.replace("[0,1,{}]", "[0,true,{}]"),
        good.replace("[0,1,{}]", "[0,1,[]]"),
        good.replace("[1,2,20,4]", "[1,2,20]"),
        good.replace("[1,2,20,4]", "[1,2,20,4.5]"),
        good.replace(r#"{"20453":"#, r#"{"monday":"#),
    ];
    for (n, text) in cases.iter().enumerate() {
        assert_ne!(text, &good, "case {n} changed nothing");
        assert_eq!(decode(text), None, "case {n}");
    }
}

#[test]
fn models_that_hold_more_than_their_tally_are_dropped_and_the_rest_is_kept() {
    let (history, ledger) = with_detail();
    let good = encode(&history, &ledger).unwrap();
    for (n, more) in ["[2,2,20,4]", "[1,3,20,4]", "[1,2,31,4]", "[1,2,20,6]"]
        .iter()
        .enumerate()
    {
        let text = good.replace("[1,2,20,4]", more);
        let (loaded, _) = decode(&text).unwrap();
        let s = &loaded.sessions["s1"];
        let d = &s.hour_detail[&1_767_322_800];
        assert!(d.models.is_empty(), "case {n}");
        assert_eq!(d.requests, 4, "case {n}");
        assert_eq!(s.hours, history.sessions["s1"].hours, "case {n}");
    }
    let exact = good.replace("[1,2,20,4]", "[1,2,30,5]");
    let (loaded, _) = decode(&exact).unwrap();
    assert_eq!(
        loaded.sessions["s1"].hour_detail[&1_767_322_800].models["claude-alpha"],
        counts(1, 2, 30, 5)
    );
    // A day with no tally can hold no tokens of a model.
    let lone = good.replace(r#""20453":[0,1,{}]"#, r#""20453":[0,1,{"m":[0,0,0,1]}]"#);
    let (loaded, _) = decode(&lone).unwrap();
    assert!(loaded.sessions["s1"].day_detail[&20_453].models.is_empty());
    assert!(!loaded.sessions["s1"].days.contains_key(&20_453));
}

#[test]
fn a_model_name_ccworld_would_not_keep_is_dropped_on_loading() {
    let (history, ledger) = with_detail();
    let good = encode(&history, &ledger).unwrap();
    let long = "m".repeat(65);
    for (n, name) in [long.as_str(), "", "two words", "claude?"]
        .iter()
        .enumerate()
    {
        let text = good.replace(r#""claude-alpha":"#, &format!(r#""{name}":"#));
        assert_ne!(text, good, "case {n} changed nothing");
        let (loaded, _) = decode(&text).unwrap();
        let d = &loaded.sessions["s1"].hour_detail[&1_767_322_800];
        assert!(d.models.is_empty(), "case {n}");
        assert_eq!(d.requests, 4, "case {n}");
    }
    let longest = "m".repeat(64);
    let text = good.replace("claude-alpha", &longest);
    let (loaded, _) = decode(&text).unwrap();
    let models = &loaded.sessions["s1"].hour_detail[&1_767_322_800].models;
    assert_eq!(models[&longest], counts(1, 2, 20, 4));
}
