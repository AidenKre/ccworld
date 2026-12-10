//! Tests for the `spend` member of the history file: a file of the previous format loads and
//! saves unchanged, a spend saved loads as it was, the parts an older ccworld reads keep their
//! shape, names ccworld would not keep load as `unknown`, and a wrong shape is damage. All on
//! text written by hand.

use crate::claude::tokens_file::codec::{decode, encode};
use crate::tokens::spend::{HelperUse, MAX_READ_FILES, MORE, Spend, ToolUse, UNKNOWN, Use};
use crate::tokens::{Counts, Detail, History, Ledger, Starter};
use ccworld_json::{Value, parse};

/// A version 1 file as the code before this change wrote it: an hour with a detail, a day
/// with a compaction only, and one file with two ids.
const PREVIOUS: &str = r#"{"version":1,"backfill_done":true,"sessions":{"s1":{"name":"harbour","folder":"alpha","keeper":false,"hours":{"1767322800":[1,2,30,5,1,3,2]},"days":{"20454":[10,20,300,50,2,9,0]},"detail":{"hours":{"1767322800":[2,0,{"claude-alpha":[1,2,30,5]}]},"days":{"20453":[0,1,{}]}}}},"files":{"/t/a.jsonl":{"ino":7,"len":900,"mtime":1767323045000,"offset":900,"first":true,"first_side":false,"session":"s1","ids":["00000000000000aa","00000000000000bb"]}}}
"#;

fn counts(input: u64, cache_write: u64, cache_read: u64, output: u64) -> Counts {
    Counts {
        input,
        cache_write,
        cache_read,
        output,
    }
}

fn spent() -> Spend {
    let mut s = Spend {
        context: [1, 0, 0, 1],
        largest: 160_000,
        ..Spend::default()
    };
    s.started_by[Starter::User.index()] = Use {
        requests: 2,
        counts: counts(1, 2, 30, 5),
    };
    s.helpers.insert(
        "00000000000000c1".to_owned(),
        HelperUse {
            label: "Explore".to_owned(),
            model: "claude-alpha".to_owned(),
            counts: counts(1, 0, 0, 2),
            requests: 1,
        },
    );
    s
}

fn with_spend() -> (History, Ledger) {
    let (mut history, mut ledger) = decode(PREVIOUS).unwrap();
    let s = history.sessions.get_mut("s1").unwrap();
    s.hour_detail.get_mut(&1_767_322_800).unwrap().spend = spent();
    s.day_detail.insert(20_454, Detail::default());
    s.day_detail.get_mut(&20_454).unwrap().spend.largest = 7;
    let mut cursors = ledger.cursors().clone();
    for c in cursors.values_mut() {
        c.at.started = [Starter::Task, Starter::Session];
    }
    ledger = Ledger::from_cursors(cursors);
    (history, ledger)
}

#[test]
fn a_history_of_the_previous_format_loads_and_saves_unchanged() {
    let (history, ledger) = decode(PREVIOUS).unwrap();
    let s = &history.sessions["s1"];
    assert_eq!(s.hours[&1_767_322_800].counts, counts(1, 2, 30, 5));
    assert_eq!(s.days[&20_454].counts, counts(10, 20, 300, 50));
    assert_eq!(s.hour_detail[&1_767_322_800].requests, 2);
    assert_eq!(s.hour_detail[&1_767_322_800].spend, Spend::default());
    assert_eq!(s.day_detail[&20_453].compactions, 1);
    let started = ledger.cursors().values().map(|c| c.at.started);
    assert!(started.into_iter().all(|s| s == [Starter::Other; 2]));
    assert_eq!(encode(&history, &ledger).unwrap(), PREVIOUS);
}

#[test]
fn a_spend_is_saved_beside_the_detail_and_loads_as_it_was() {
    let (history, ledger) = with_spend();
    let text = encode(&history, &ledger).unwrap();
    assert!(text.contains(concat!(
        r#""spend":{"hours":{"1767322800":[{"00000000000000c1":["Explore","claude-alpha","#,
        r#"1,0,0,2,1]},[1,0,0,1,160000],[[2,1,2,30,5],[0,0,0,0,0],[0,0,0,0,0],"#,
        r#"[0,0,0,0,0]],{},0]},"days":{"20454":[{},[0,0,0,0,7],"#
    )));
    assert!(text.contains(r#""started":["task","session"]"#));
    assert_eq!(decode(&text), Some((history, ledger)));
}

#[test]
fn the_parts_an_older_ccworld_reads_keep_their_shape() {
    let (history, ledger) = with_spend();
    let mut top = parse(&encode(&history, &ledger).unwrap()).unwrap();
    // Without the members this change adds, the file is one of the previous format.
    for (_, s) in sessions(&mut top) {
        assert!(s.remove("spend").is_some());
    }
    let files = top.get_mut("files").unwrap();
    let Value::Object(files) = files else {
        panic!("files is an object");
    };
    for (_, c) in files {
        assert!(c.remove("started").is_some());
    }
    let mut older = top.to_compact();
    older.push('\n');
    let (loaded, _) = decode(&older).unwrap();
    let s = &loaded.sessions["s1"];
    assert_eq!(s.hours, history.sessions["s1"].hours);
    assert_eq!(s.days, history.sessions["s1"].days);
    assert_eq!(s.hour_detail[&1_767_322_800].requests, 2);
    assert!(older.contains(
        r#""detail":{"hours":{"1767322800":[2,0,{"claude-alpha":[1,2,30,5]}]},"days":{"20453":[0,1,{}],"20454":[0,0,{}]}}"#
    ));
}

fn sessions(top: &mut Value) -> &mut Vec<(String, Value)> {
    let Some(Value::Object(sessions)) = top.get_mut("sessions") else {
        panic!("sessions is an object");
    };
    sessions
}

/// `PREVIOUS` with `spend` as the session's spend member.
fn with_member(spend: &str) -> String {
    PREVIOUS.replace(
        r#""days":{"20453":[0,1,{}]}}}}"#,
        &format!(r#""days":{{"20453":[0,1,{{}}]}}}},"spend":{spend}}}}}"#),
    )
}

#[test]
fn names_ccworld_would_not_keep_load_as_unknown_and_odd_helper_keys_are_dropped() {
    let text = with_member(concat!(
        r#"{"hours":{"1767322800":[{"00000000000000c1":["has space","claude alpha",1,0,0,2,1],"#,
        r#""more":["more","m",0,0,0,1,1],"not-a-hash":["Plan","m",0,0,0,9,9]},"#,
        r#"[0,0,0,0,0],[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0]]]},"days":{}}"#
    ));
    let (history, _) = decode(&text).unwrap();
    let helpers = &history.sessions["s1"].hour_detail[&1_767_322_800]
        .spend
        .helpers;
    assert_eq!(helpers.len(), 2);
    let kept = &helpers["00000000000000c1"];
    assert_eq!(
        (kept.label.as_str(), kept.model.as_str()),
        (UNKNOWN, UNKNOWN)
    );
    assert_eq!(helpers[MORE].requests, 1);
}

#[test]
fn a_spend_of_the_wrong_shape_is_damage() {
    let empty_started = "[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0]]";
    let bad = [
        "[]".to_owned(),
        r#"{"hours":{}}"#.to_owned(),
        r#"{"hours":{"x":[{},[0,0,0,0,0],[]]},"days":{}}"#.to_owned(),
        r#"{"hours":{"1":[{},[0,0,0,0],[]]},"days":{}}"#.to_owned(),
        r#"{"hours":{"1":[{},[0,0,0,0,0],[[0,0,0,0,0]]]},"days":{}}"#.to_owned(),
        r#"{"hours":{"1":[{},[0,0,0,0,0],[[0,0,0,0],[],[],[]]]},"days":{}}"#.to_owned(),
        format!(
            r#"{{"hours":{{"1":[{{"00000000000000c1":["a","b",1,2]}},[0,0,0,0,0],{empty_started}]}},"days":{{}}}}"#
        ),
        format!(
            r#"{{"hours":{{"1":[{{"00000000000000c1":["a",7,1,2,3,4,5]}},[0,0,0,0,0],{empty_started}]}},"days":{{}}}}"#
        ),
        format!(
            r#"{{"hours":{{"1":[{{"00000000000000c1":[]}},[0,0,0,0,0],{empty_started}]}},"days":{{}}}}"#
        ),
        format!(r#"{{"hours":{{"1":[[],[0,0,0,0,0],{empty_started}]}},"days":{{}}}}"#),
        format!(r#"{{"hours":{{}},"days":{{"1":[{{}},[0,0,0,0,"x"],{empty_started}]}}}}"#),
    ];
    for spend in bad {
        assert_eq!(decode(&with_member(&spend)), None, "{spend}");
    }
    let good = format!(r#"{{"hours":{{}},"days":{{"20454":[{{}},[0,0,0,0,3],{empty_started}]}}}}"#);
    let (history, _) = decode(&with_member(&good)).unwrap();
    assert_eq!(history.sessions["s1"].day_detail[&20_454].spend.largest, 3);
}

#[test]
fn a_starter_a_file_does_not_name_is_other() {
    let text = PREVIOUS.replace(
        r#""session":"s1","ids""#,
        r#""started":["user","nobody"],"session":"s1","ids""#,
    );
    let (_, ledger) = decode(&text).unwrap();
    let started = ledger.cursors().values().next().unwrap().at.started;
    assert_eq!(started, [Starter::User, Starter::Other]);
    let odd = PREVIOUS.replace(
        r#""session":"s1","ids""#,
        r#""started":7,"session":"s1","ids""#,
    );
    let (_, ledger) = decode(&odd).unwrap();
    let started = ledger.cursors().values().next().unwrap().at.started;
    assert_eq!(started, [Starter::Other; 2]);
}

#[test]
fn tools_repeats_and_read_files_are_saved_and_load_as_they_were() {
    let (mut history, ledger) = with_spend();
    let s = history.sessions.get_mut("s1").unwrap();
    s.read_files = (0..3).collect();
    let spend = &mut s.hour_detail.get_mut(&1_767_322_800).unwrap().spend;
    spend.tools.insert(
        "Read".to_owned(),
        ToolUse {
            calls: 3,
            result_tokens: 12_000,
            large_results: 1,
        },
    );
    spend.repeat_reads = 2;
    let text = encode(&history, &ledger).unwrap();
    assert!(
        text.contains(r#"[0,0,0,0,0]],{"Read":[3,12000,1]},2]}"#),
        "{text}"
    );
    assert!(text.contains(r#""reads":["0000000000000000","0000000000000001","0000000000000002"]"#));
    assert_eq!(decode(&text), Some((history, ledger)));
}

#[test]
fn an_unkept_tool_name_loads_as_unknown_and_a_bad_tool_is_damage() {
    let started = "[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0]]";
    let tools =
        |t: &str| format!(r#"{{"hours":{{"1":[{{}},[0,0,0,0,0],{started},{t},4]}},"days":{{}}}}"#);
    let text = with_member(&tools(r#"{"a b":[1,2,3],"c d":[1,0,0],"Bash":[1,0,0]}"#));
    let (history, _) = decode(&text).unwrap();
    let spend = &history.sessions["s1"].hour_detail[&1].spend;
    assert_eq!(spend.tools[UNKNOWN].calls, 2);
    assert_eq!(spend.tools[UNKNOWN].result_tokens, 2);
    assert_eq!(spend.tools["Bash"].calls, 1);
    assert_eq!(spend.repeat_reads, 4);
    for bad in [r#"{"Bash":[1,2]}"#, r#"{"Bash":"x"}"#, "[]"] {
        assert_eq!(decode(&with_member(&tools(bad))), None, "{bad}");
    }
    let odd_repeat =
        format!(r#"{{"hours":{{"1":[{{}},[0,0,0,0,0],{started},{{}},"x"]}},"days":{{}}}}"#);
    assert_eq!(decode(&with_member(&odd_repeat)), None);
}

#[test]
fn read_files_past_the_cap_are_dropped_on_load_and_a_bad_hash_is_damage() {
    let hashes: Vec<String> = (0..=MAX_READ_FILES)
        .map(|n| format!(r#""{n:016x}""#))
        .collect();
    let text = with_member(&format!(
        r#"{{"hours":{{}},"days":{{}},"reads":[{}]}}"#,
        hashes.join(",")
    ));
    let (history, _) = decode(&text).unwrap();
    assert_eq!(history.sessions["s1"].read_files.len(), MAX_READ_FILES);
    let bad = with_member(r#"{"hours":{},"days":{},"reads":["zz"]}"#);
    assert_eq!(decode(&bad), None);
    let not_list = with_member(r#"{"hours":{},"days":{},"reads":7}"#);
    assert_eq!(decode(&not_list), None);
}
