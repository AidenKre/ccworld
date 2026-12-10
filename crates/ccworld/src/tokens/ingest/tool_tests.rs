//! Tests for the tool calls and results that reading transcripts counts, end to end on files
//! written by hand: a result named by its call, one whose call was not read, a file read twice,
//! a fork's copy counted once, and a path and result text that are never saved.

use super::tests::{big, collector, cycle};
use super::*;
use crate::testutil::TempDir;
use crate::tokens::spend::{Spend, ToolUse};

/// Text that stands for a private path and result: it must never be saved.
const MARKER: &str = "zebrafinch";

/// 2026-01-02T03:04:05Z in ms, and a pass long after it.
const T0: u64 = 1_767_323_045_000;
const LATE: u64 = T0 + 10 * KEEP_MS;

fn call(msg: &str, id: &str, name: &str, file: &str) -> String {
    format!(
        r#"{{"type":"assistant","timestamp":"2026-01-02T03:04:05.000Z","message":{{"id":"{msg}","model":"claude-x","content":[{{"type":"tool_use","id":"{id}","name":"{name}","input":{{"file_path":"/w/{MARKER}/{file}"}}}}],"usage":{{"input_tokens":1,"output_tokens":1}}}}}}"#
    )
}

fn result(id: &str, bytes: usize) -> String {
    let text = MARKER.repeat(bytes / MARKER.len());
    format!(
        r#"{{"type":"user","timestamp":"2026-01-02T03:04:06.000Z","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"{id}","content":"{text}"}}]}}}}"#
    )
}

fn text(lines: &[String]) -> String {
    lines.iter().flat_map(|l| [l.as_str(), "\n"]).collect()
}

fn spend(c: &Collector) -> Spend {
    let mut sum = Spend::default();
    for s in c.history().sessions.values() {
        for d in s.hour_detail.values().chain(s.day_detail.values()) {
            sum.add(&d.spend);
        }
    }
    sum
}

#[test]
fn calls_results_and_repeated_reads_are_counted_once_each() {
    let tmp = TempDir::new("tools-ingest");
    let lines = [
        call("m1", "t1", "Read", "a.rs"),
        result("t1", 40_040),
        call("m2", "t2", "Read", "a.rs"),
        result("t2", 100),
        call("m3", "t3", "Read", "b.rs"),
        call("m3", "t4", "Bash", "x"),
        result("gone", 400),
    ];
    tmp.write("p/a/s1.jsonl", &text(&lines));
    // A fork copies the lines; nothing in it counts again.
    tmp.write("p/a/s2.jsonl", &text(&lines));
    let mut c = collector();
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    let s = spend(&c);
    assert_eq!(
        s.tools["Read"],
        ToolUse {
            calls: 3,
            result_tokens: 10_010 + 25,
            large_results: 1,
        }
    );
    assert_eq!(s.tools["Bash"].calls, 1);
    assert_eq!(s.tools["unknown"].result_tokens, 100);
    assert_eq!(s.repeat_reads, 1);
    assert_eq!(c.history().sessions["s1"].read_files.len(), 2);
    let dir = crate::claude::tokens_file::dir(tmp.path());
    let uid = std::os::unix::fs::MetadataExt::uid(&std::fs::metadata(tmp.path()).unwrap());
    let lock = crate::claude::tokens_file::lock(&dir, uid, 0)
        .unwrap()
        .unwrap();
    crate::claude::tokens_file::save(&lock, &dir, c.history(), c.ledger()).unwrap();
    let saved = crate::sys::read_capped(&dir.join("history.json"), 1 << 20)
        .unwrap()
        .unwrap();
    assert!(saved.contains(r#""Read":[3,10035,1]"#), "{saved}");
    assert!(!saved.contains(MARKER));
    assert!(!saved.contains("a.rs"));
}
