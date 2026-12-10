//! `tokens --json` with the detail of record 0082, end to end in a temporary home: replies of
//! two models, one read twice and topped up, and a compaction copied into a fork, read from
//! transcripts written by hand, saved, and printed; and a history file saved before the detail
//! was kept, written by hand.

use super::*;
use crate::claude::tokens_file;
use crate::tokens::ingest::{Budget, Collector, scan};
use crate::tokens::{History, Ledger};

const ONE: &str = "11111111-2222-3333-4444-555555555555";
const FORK: &str = "22222222-2222-3333-4444-555555555555";

fn tokens(w: &World, window: &[&str]) -> Done {
    let mut args = vec!["tokens", "--json"];
    args.extend_from_slice(window);
    run(w, "", &args)
}

/// An `assistant` line of reply `id` at 22:`min` on 2023-11-14 (the hour the tests' clock is
/// in), naming `model`.
fn reply(id: &str, model: &str, min: u32, input: u64, output: u64) -> String {
    format!(
        r#"{{"type":"assistant","cwd":"/work/alpha","timestamp":"2023-11-14T22:{min:02}:00.000Z","message":{{"id":"{id}","model":"{model}","usage":{{"input_tokens":{input},"cache_creation_input_tokens":100,"cache_read_input_tokens":1000,"output_tokens":{output}}}}}}}"#
    )
}

/// A compaction mark of the shape `claude::transcript` reads.
const COMPACTED: &str = r#"{"type":"system","subtype":"compact_boundary","content":"Conversation compacted","timestamp":"2023-11-14T22:05:00.000Z","uuid":"c1","compactMetadata":{"trigger":"auto","preTokens":150000}}"#;

fn lines(lines: &[String]) -> String {
    lines.iter().flat_map(|l| [l.as_str(), "\n"]).collect()
}

/// Reads every transcript under the test's home into a history and saves it, as ccworld does.
fn collect_and_save(w: &World) {
    let projects = w.dir.path().join(".claude/projects");
    let mut collector = Collector::new(History::default(), Ledger::default());
    let budget = Budget {
        bytes: u64::MAX / 2,
        until_ms: u64::MAX,
    };
    collector.cycle(&scan(&projects), &budget, 1_700_000_000_000, &|| 0);
    let dir = tokens_file::dir(&w.state());
    let lock = tokens_file::lock(&dir, w.uid, 0).unwrap().unwrap();
    tokens_file::save(&lock, &dir, collector.history(), collector.ledger()).unwrap();
}

#[test]
fn two_models_a_reply_read_twice_and_a_copied_compaction_print_once_each() {
    let w = World::new();
    let first = reply("msg_1", "claude-alpha", 1, 3, 10);
    w.dir.write(
        &format!(".claude/projects/-work-alpha/{ONE}.jsonl"),
        &lines(&[
            first.clone(),
            reply("msg_1", "claude-alpha", 1, 3, 12),
            first.clone(),
            reply("msg_2", "claude-beta", 2, 5, 20),
            COMPACTED.to_owned(),
            reply("msg_3", "claude-alpha", 6, 2000, 30),
        ]),
    );
    w.dir.write(
        &format!(".claude/projects/-work-alpha/{FORK}.jsonl"),
        &lines(&[first, COMPACTED.to_owned()]),
    );
    collect_and_save(&w);
    let done = tokens(&w, &["--range", "1h"]);
    assert_eq!((done.code, done.err.as_str()), (0, ""));
    let session = concat!(
        r#"{"id":"11111111-2222-3333-4444-555555555555","name":"","folder":"alpha","#,
        r#""keeper":false,"input":2008,"cache_write":300,"cache_read":3000,"output":62,"#,
        r#""subagent_output":0,"cold":1,"judged":2,"requests":3,"compactions":1,"#,
        r#""models":{"claude-alpha":{"input":2003,"cache_write":200,"cache_read":2000,"#,
        r#""output":42},"claude-beta":{"input":5,"cache_write":100,"cache_read":1000,"#,
        r#""output":20}},"helpers":[],"context":{"under_50k":3,"from_50k":0,"from_100k":0,"#,
        r#""over_150k":0,"largest":3100},"started_by":{"user":{"requests":0,"input":0,"#,
        r#""cache_write":0,"cache_read":0,"output":0},"session":{"requests":0,"input":0,"#,
        r#""cache_write":0,"cache_read":0,"output":0},"task":{"requests":0,"input":0,"#,
        r#""cache_write":0,"cache_read":0,"output":0},"other":{"requests":3,"input":2008,"#,
        r#""cache_write":300,"cache_read":3000,"output":62}}}"#
    );
    assert!(
        done.out.contains(&format!(r#""sessions":[{session}]}}"#)),
        "{}",
        done.out
    );
    assert!(!done.out.contains(FORK), "{}", done.out);
    let since = tokens(&w, &["--since", "1699999200"]);
    assert!(since.out.contains(session), "{}", since.out);
}

/// A history file as ccworld saved it before the detail was kept.
const OLD_FILE: &str = r#"{"version":1,"backfill_done":true,"sessions":{"11111111-2222-3333-4444-555555555555":{"name":"harbour","folder":"shipyard","keeper":false,"hours":{"1699999200":[1,2,30,5,1,3,2]},"days":{}}},"files":{}}
"#;

#[test]
fn a_history_saved_before_the_detail_prints_its_tokens_as_unknown() {
    let w = World::new();
    let dir = tokens_file::dir(&w.state());
    ensure_private_dir(&dir, w.uid).unwrap();
    fs::write(dir.join("history.json"), OLD_FILE).unwrap();
    let stat = || {
        let meta = fs::metadata(dir.join("history.json")).unwrap();
        (meta.len(), meta.modified().unwrap())
    };
    let before = stat();
    let done = tokens(&w, &["--range", "1h"]);
    assert_eq!((done.code, done.err.as_str()), (0, ""));
    let expected = format!(
        "{}{}}}]",
        concat!(
            r#""input":1,"cache_write":2,"cache_read":30,"output":5,"subagent_output":2,"#,
            r#""cold":1,"judged":3,"requests":0,"compactions":0,"models":{"unknown":"#,
            r#"{"input":1,"cache_write":2,"cache_read":30,"output":5}},"#
        ),
        super::tokens::NO_SPEND
    );
    assert!(done.out.contains(&expected), "{}", done.out);
    assert_eq!(stat(), before);
}
