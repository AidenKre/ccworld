//! Tests for what reading transcripts adds to a bucket's spend, end to end on files written by
//! hand: each prompt origin in a stream, a helper with and without its meta file, a reply
//! copied into a fork counted once, a starter kept across a resumed read, and a marker word in
//! the text that must reach neither the saved history nor the printed line.

use super::tests::{big, collector, cycle};
use super::*;
use crate::claude::tokens_file::report::{self, Window};
use crate::testutil::TempDir;
use crate::tokens::range::{Range, details, query};
use crate::tokens::spend::{MORE, Spend, UNKNOWN};
use crate::tokens::{Starter, id_hash};
use std::fs;

/// A word that stands for private text: it must never be kept or printed.
const MARKER: &str = "zebrafinch";

/// 2026-01-02T03:04:05Z in ms, and a pass long after it.
const T0: u64 = 1_767_323_045_000;
const LATE: u64 = T0 + 10 * KEEP_MS;

fn reply(id: &str, input: u64) -> String {
    format!(
        r#"{{"type":"assistant","cwd":"/work/alpha","timestamp":"2026-01-02T03:04:05.000Z","message":{{"id":"{id}","model":"claude-x","content":[{{"type":"text","text":"{MARKER}"}}],"usage":{{"input_tokens":{input},"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":1}}}}}}"#
    )
}

fn prompt(origin: &str) -> String {
    format!(
        r#"{{"type":"user","timestamp":"2026-01-02T03:04:00.000Z","origin":{origin},"message":{{"role":"user","content":"{MARKER}"}}}}"#
    )
}

fn text(lines: &[String]) -> String {
    lines.iter().flat_map(|l| [l.as_str(), "\n"]).collect()
}

fn spend(c: &Collector, session: &str) -> Spend {
    let mut sum = Spend::default();
    let s = &c.history().sessions[session];
    for d in s.hour_detail.values().chain(s.day_detail.values()) {
        sum.add(&d.spend);
    }
    sum
}

#[test]
fn each_request_belongs_to_the_latest_prompt_in_its_stream() {
    let tmp = TempDir::new("spend-origins");
    tmp.write(
        "p/a/s1.jsonl",
        &text(&[
            reply("m0", 1),
            prompt(r#"{"kind":"human"}"#),
            reply("m1", 10),
            reply("m2", 10),
            prompt(r#"{"kind":"peer"}"#),
            reply("m3", 100),
            prompt(r#"{"kind":"peer","handback":{}}"#),
            reply("m4", 1000),
            prompt(r#"{"kind":"task-notification"}"#),
            reply("m5", 1000),
            prompt(r#"{"kind":"coordinator"}"#),
            reply("m6", 5),
            prompt(r#"{"kind":"channel"}"#),
            reply("m7", 5),
        ]),
    );
    let mut c = collector();
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    let s = spend(&c, "s1");
    let by = |st: Starter| s.started_by[st.index()];
    assert_eq!(
        (by(Starter::User).requests, by(Starter::User).counts.input),
        (2, 20)
    );
    assert_eq!(
        (
            by(Starter::Session).requests,
            by(Starter::Session).counts.input
        ),
        (1, 100)
    );
    assert_eq!(
        (by(Starter::Task).requests, by(Starter::Task).counts.input),
        (2, 2000)
    );
    assert_eq!(
        (by(Starter::Other).requests, by(Starter::Other).counts.input),
        (3, 11)
    );
    assert_eq!(s.context, [8, 0, 0, 0]);
}

#[test]
fn a_starter_is_kept_across_a_read_that_resumes() {
    let tmp = TempDir::new("spend-resume");
    let file = tmp.write(
        "p/a/s1.jsonl",
        &text(&[prompt(r#"{"kind":"human"}"#), reply("m1", 1)]),
    );
    let (history, ledger) = {
        let mut c = collector();
        cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
        (c.history().clone(), c.ledger().clone())
    };
    assert_eq!(ledger.cursors()[&file].at.started[0], Starter::User);
    super::tests::append(&file, &text(&[reply("m2", 2)]));
    let mut c = Collector::new(history, ledger);
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE + 1);
    assert_eq!(
        spend(&c, "s1").started_by[Starter::User.index()].requests,
        2
    );
}

#[test]
fn a_helper_is_known_by_its_file_with_or_without_its_meta() {
    let tmp = TempDir::new("spend-helpers");
    tmp.write("p/a/s1.jsonl", &text(&[reply("m0", 1)]));
    tmp.write(
        "p/a/s1/subagents/agent-x1.jsonl",
        &text(&[reply("h1", 2), reply("h2", 3)]),
    );
    tmp.write(
        "p/a/s1/subagents/agent-x1.meta.json",
        &format!(r#"{{"agentType":"Explore","model":"claude-y","description":"{MARKER}"}}"#),
    );
    tmp.write("p/a/s1/subagents/agent-x2.jsonl", &text(&[reply("h3", 4)]));
    let mut c = collector();
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    let s = spend(&c, "s1");
    let with = &s.helpers[&format!("{:016x}", id_hash("agent-x1.jsonl"))];
    assert_eq!(
        (with.label.as_str(), with.model.as_str()),
        ("Explore", "claude-x")
    );
    assert_eq!((with.requests, with.counts.input), (2, 5));
    let without = &s.helpers[&format!("{:016x}", id_hash("agent-x2.jsonl"))];
    assert_eq!((without.label.as_str(), without.requests), (UNKNOWN, 1));
    assert_eq!(s.helpers.len(), 2);
    assert!(!s.helpers.contains_key(MORE));
}

#[test]
fn a_reply_copied_into_a_fork_counts_once() {
    let tmp = TempDir::new("spend-fork");
    let lines = [prompt(r#"{"kind":"human"}"#), reply("m1", 7)];
    tmp.write("p/a/s1.jsonl", &text(&lines));
    tmp.write("p/a/s2.jsonl", &text(&lines));
    let mut c = collector();
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    let mut both = Spend::default();
    for id in c.history().sessions.keys() {
        both.add(&spend(&c, id));
    }
    assert_eq!(both.started_by[Starter::User.index()].requests, 1);
    assert_eq!(both.context, [1, 0, 0, 0]);
}

#[test]
fn a_marker_word_in_the_text_is_neither_saved_nor_printed() {
    let tmp = TempDir::new("spend-marker");
    tmp.write(
        "p/a/s1.jsonl",
        &text(&[prompt(r#"{"kind":"human"}"#), reply("m1", 7)]),
    );
    tmp.write("p/a/s1/subagents/agent-x1.jsonl", &text(&[reply("h1", 2)]));
    tmp.write(
        "p/a/s1/subagents/agent-x1.meta.json",
        &format!(r#"{{"agentType":"Plan","description":"{MARKER}"}}"#),
    );
    let mut c = collector();
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    let dir = crate::claude::tokens_file::dir(tmp.path());
    let uid = std::os::unix::fs::MetadataExt::uid(&fs::metadata(tmp.path()).unwrap());
    let lock = crate::claude::tokens_file::lock(&dir, uid, 0)
        .unwrap()
        .unwrap();
    crate::claude::tokens_file::save(&lock, &dir, c.history(), c.ledger()).unwrap();
    let saved = crate::sys::read_capped(&dir.join("history.json"), 1 << 20)
        .unwrap()
        .unwrap();
    assert!(saved.contains(r#""spend""#));
    assert!(!saved.contains(MARKER));
    let now_s = LATE / 1000;
    let table = query(
        c.history(),
        Range::named("all").unwrap(),
        now_s,
        &std::collections::BTreeSet::default(),
        &|_| 0,
    );
    let detail = details(c.history(), Range::named("all").unwrap(), now_s, &|_| 0);
    let window = Window {
        kind: "range",
        range: Some("all"),
        from_s: None,
        until_s: now_s,
    };
    let line = report::line(&window, &table, &detail, c.history(), None, true);
    assert!(line.contains(r#""label":"Plan""#), "{line}");
    assert!(!line.contains(MARKER), "{line}");
}
