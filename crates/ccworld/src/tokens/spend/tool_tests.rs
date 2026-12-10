//! Tests for the tools a session called: calls, result sizes at the large edge, reads of a
//! file read before, the caps on files remembered and on tool names, and folding into a day.

use super::*;
use crate::claude::transcript::tools::{ToolCall, ToolResult};
use crate::tokens::History;
use std::collections::BTreeSet;

/// 2026-01-02T03:00:00Z, an hour start.
const H: u64 = 1_767_322_800;

fn call(id: &str, name: &str, file: Option<u64>) -> ToolCall {
    ToolCall {
        id: id.to_owned(),
        name: name.to_owned(),
        file,
        ts_ms: (H + 60) * 1000,
    }
}

fn result(bytes: u64) -> ToolResult {
    ToolResult {
        id: "t".to_owned(),
        bytes,
        ts_ms: (H + 120) * 1000,
    }
}

fn spend(h: &History) -> Spend {
    let mut sum = Spend::default();
    let s = &h.sessions["s1"];
    for d in s.hour_detail.values().chain(s.day_detail.values()) {
        sum.add(&d.spend);
    }
    sum
}

#[test]
fn calls_are_counted_by_tool() {
    let mut h = History::default();
    h.add_tool_call("s1", &call("a", "Bash", None));
    h.add_tool_call("s1", &call("b", "Bash", None));
    h.add_tool_call("s1", &call("c", "unknown", None));
    let s = spend(&h);
    assert_eq!(s.tools["Bash"].calls, 2);
    assert_eq!(s.tools["unknown"].calls, 1);
    assert_eq!(s.repeat_reads, 0);
}

#[test]
fn a_result_is_large_only_past_ten_thousand_tokens() {
    let mut h = History::default();
    h.add_tool_result("s1", "Read", &result(40_000));
    h.add_tool_result("s1", "Read", &result(40_003));
    let s = spend(&h);
    assert_eq!(
        s.tools["Read"],
        ToolUse {
            calls: 0,
            result_tokens: 20_000,
            large_results: 0,
        }
    );
    h.add_tool_result("s1", "Read", &result(40_004));
    h.add_tool_result("s1", "Grep", &result(7));
    let s = spend(&h);
    assert_eq!(
        s.tools["Read"],
        ToolUse {
            calls: 0,
            result_tokens: 30_001,
            large_results: 1,
        }
    );
    assert_eq!(s.tools["Grep"].result_tokens, 1);
}

#[test]
fn a_file_read_twice_is_one_repeat_and_two_files_read_once_are_none() {
    let mut h = History::default();
    h.add_tool_call("s1", &call("a", "Read", Some(1)));
    h.add_tool_call("s1", &call("b", "Read", Some(2)));
    assert_eq!(spend(&h).repeat_reads, 0);
    h.add_tool_call("s1", &call("c", "Read", Some(1)));
    let s = spend(&h);
    assert_eq!(s.repeat_reads, 1);
    assert_eq!(s.tools["Read"].calls, 3);
    assert_eq!(h.sessions["s1"].read_files, BTreeSet::from([1, 2]));
    h.add_tool_call("s2", &call("d", "Read", Some(1)));
    assert_eq!(h.sessions["s2"].hour_detail[&H].spend.repeat_reads, 0);
}

#[test]
fn files_past_the_cap_are_not_remembered() {
    let mut h = History::default();
    let cap = u64::try_from(MAX_READ_FILES).unwrap();
    for file in 0..=cap {
        h.add_tool_call("s1", &call("a", "Read", Some(file)));
    }
    assert_eq!(h.sessions["s1"].read_files.len(), MAX_READ_FILES);
    h.add_tool_call("s1", &call("b", "Read", Some(cap)));
    h.add_tool_call("s1", &call("c", "Read", Some(cap - 1)));
    assert_eq!(spend(&h).repeat_reads, 1);
}

#[test]
fn tools_fold_into_their_day_and_add() {
    let mut h = History::default();
    h.add_tool_call("s1", &call("a", "Read", Some(1)));
    h.add_tool_call("s1", &call("b", "Read", Some(1)));
    h.add_tool_result("s1", "Read", &result(80_000));
    let before = spend(&h);
    assert!(h.fold(H + 40 * 86_400, &|_| 0));
    let day = i64::try_from(H / 86_400).unwrap();
    assert_eq!(h.sessions["s1"].day_detail[&day].spend, before);
    let mut twice = before.clone();
    twice.add(&before);
    assert_eq!(
        twice.tools["Read"],
        ToolUse {
            calls: 4,
            result_tokens: 40_000,
            large_results: 2,
        }
    );
    assert_eq!(twice.repeat_reads, 2);
}

#[test]
fn a_session_keeps_a_hundred_tool_names_apart_and_sums_the_rest_under_more() {
    let mut h = History::default();
    for n in 0..MAX_TOOLS + 50 {
        let name = format!("tool{n}");
        h.add_tool_call("s1", &call(&format!("c{n}"), &name, None));
        h.add_tool_result("s1", &name, &result(400));
    }
    // A name kept already stays apart, past the cap too.
    h.add_tool_call("s1", &call("again", "tool0", None));
    let s = spend(&h);
    assert_eq!(s.tools.len(), MAX_TOOLS + 1);
    assert_eq!(s.tools["tool0"].calls, 2);
    assert_eq!(s.tools["tool0"].result_tokens, 100);
    assert_eq!(s.tools[&format!("tool{}", MAX_TOOLS - 1)].calls, 1);
    assert!(!s.tools.contains_key(&format!("tool{MAX_TOOLS}")));
    assert_eq!(
        s.tools[MORE],
        ToolUse {
            calls: 50,
            result_tokens: 5_000,
            large_results: 0,
        }
    );

    // The cap is per session.
    h.add_tool_call("s2", &call("x", "Bash", None));
    assert_eq!(spend_of(&h, "s2").tools["Bash"].calls, 1);
}

fn spend_of(h: &History, session: &str) -> Spend {
    let mut sum = Spend::default();
    let s = &h.sessions[session];
    for d in s.hour_detail.values().chain(s.day_detail.values()) {
        sum.add(&d.spend);
    }
    sum
}

#[test]
fn tool_names_in_older_hours_and_days_count_toward_the_cap() {
    let mut h = History::default();
    for n in 0..MAX_TOOLS - 1 {
        let mut old = call(&format!("c{n}"), &format!("tool{n}"), None);
        old.ts_ms -= 3_600_000 * (1 + n as u64 % 3);
        h.add_tool_call("s1", &old);
    }
    let day = h.sessions["s1"].hour_detail.keys().next().copied().unwrap();
    let folded = h
        .sessions
        .get_mut("s1")
        .unwrap()
        .hour_detail
        .remove(&day)
        .unwrap();
    h.sessions
        .get_mut("s1")
        .unwrap()
        .day_detail
        .insert(0, folded);
    h.add_tool_call("s1", &call("last", "last", None));
    h.add_tool_call("s1", &call("past", "past", None));
    h.add_tool_result("s1", "past2", &result(8));
    let s = spend_of(&h, "s1");
    assert_eq!(s.tools["last"].calls, 1);
    assert!(!s.tools.contains_key("past"));
    assert!(!s.tools.contains_key("past2"));
    assert_eq!(s.tools[MORE].calls, 1);
    assert_eq!(s.tools[MORE].result_tokens, 2);
}
