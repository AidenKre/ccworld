//! Tests for the following of subagent transcripts, each inside its own `TempDir`.

use super::*;
use crate::claude::transcript::tree::ROUNDS;
use crate::testutil::TempDir;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::symlink;
use std::time::{Duration, UNIX_EPOCH};

/// 2023-11-14T22:15:00Z.
const NOW: u64 = 1_700_000_100_000;
/// Ten seconds before `NOW`.
const RECENT: &str = "2023-11-14T22:14:50.000Z";

struct Rig {
    dir: TempDir,
    subagents: Subagents,
    output: Vec<(u64, u64)>,
    written_ms: Option<u64>,
}

fn rig() -> Rig {
    let dir = TempDir::new("subagents");
    let subagents = Subagents::beside(&dir.path().join("s1.jsonl"));
    Rig {
        dir,
        subagents,
        output: Vec::new(),
        written_ms: None,
    }
}

fn reply_line(id: &str, ts: &str, tokens: u64) -> String {
    format!(
        r#"{{"type":"assistant","isSidechain":true,"timestamp":"{ts}","message":{{"id":"{id}","usage":{{"output_tokens":{tokens}}}}}}}"#
    )
}

/// Sets the modification time of `path` to `ms` after the epoch.
fn written_at(path: &Path, ms: u64) {
    let at = UNIX_EPOCH + Duration::from_millis(ms);
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(at)
        .unwrap();
}

impl Rig {
    /// Appends `line` to `name` under the subagent folder, as written at `NOW`.
    fn append(&self, name: &str, line: &str) -> PathBuf {
        let path = self.dir.path().join("s1/subagents").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .unwrap();
        writeln!(file, "{line}").unwrap();
        written_at(&path, NOW);
        path
    }

    fn poll(&mut self, now_ms: u64) -> bool {
        let written = &mut self.written_ms;
        self.subagents.poll(now_ms, true, &mut self.output, written)
    }

    fn total(&self) -> u64 {
        self.output.iter().map(|(_, n)| n).sum()
    }
}

#[test]
fn a_session_without_the_folder_has_no_output() {
    let mut r = rig();
    assert!(!r.poll(NOW));
    assert_eq!(r.output, []);
}

#[test]
fn only_agent_transcripts_are_read_at_the_depths_claude_code_uses() {
    let mut r = rig();
    r.append("agent-a.jsonl", &reply_line("a", RECENT, 1));
    r.append("workflows/wf/agent-b.jsonl", &reply_line("b", RECENT, 2));
    r.append(
        "workflows/wf/more/agent-c.jsonl",
        &reply_line("c", RECENT, 4),
    );
    r.append("journal.jsonl", &reply_line("d", RECENT, 8));
    r.append("agent-e.meta.json", &reply_line("e", RECENT, 16));
    r.append("other-f.jsonl", &reply_line("f", RECENT, 32));
    let outside = r.append("../agent-g.jsonl", &reply_line("g", RECENT, 64));
    symlink(outside, r.dir.path().join("s1/subagents/agent-g.jsonl")).unwrap();
    assert!(r.poll(NOW));
    assert_eq!(r.total(), 3);
}

#[test]
fn damaged_lines_and_files_add_nothing() {
    let mut r = rig();
    for line in [
        "not json",
        r#"{"type":"assistant","#,
        r#"{"type":"assistant","timestamp":"2023-11-14T22:14:50.000Z","message":{"usage":{"output_tokens":1}}}"#,
        r#"{"type":"assistant","timestamp":"2023-11-14T22:14:50.000Z","message":{"id":"x"}}"#,
        r#"{"type":"assistant","message":{"id":"y","usage":{"output_tokens":2}}}"#,
        r#"{"type":"user","timestamp":"2023-11-14T22:14:50.000Z","message":{"id":"z","usage":{"output_tokens":4}}}"#,
    ] {
        r.append("agent-a.jsonl", line);
    }
    fs::create_dir_all(r.dir.path().join("s1/subagents/agent-folder.jsonl")).unwrap();
    assert!(!r.poll(NOW));
    r.append("agent-a.jsonl", &reply_line("good", RECENT, 8));
    assert!(r.poll(NOW + 1_000));
    assert_eq!(r.total(), 8);
}

#[test]
fn the_folder_is_looked_through_every_five_seconds() {
    let mut r = rig();
    r.poll(NOW);
    r.append("agent-a.jsonl", &reply_line("a", RECENT, 1));
    assert!(!r.poll(NOW + 4_999));
    assert!(r.poll(NOW + 5_000));
    // A clock set back does not stop the looks.
    r.append("agent-b.jsonl", &reply_line("b", RECENT, 2));
    assert!(r.poll(NOW));
    assert_eq!(r.total(), 3);
}

#[test]
fn only_files_written_in_the_last_minute_are_followed() {
    let mut r = rig();
    let fresh = r.append("agent-a.jsonl", &reply_line("a", RECENT, 1));
    let stale = r.append("agent-b.jsonl", &reply_line("b", RECENT, 2));
    written_at(&fresh, NOW - 60_000);
    written_at(&stale, NOW - 60_001);
    r.poll(NOW);
    assert_eq!(r.subagents.files.keys().collect::<Vec<_>>(), [&fresh]);
    assert_eq!(r.total(), 1);
}

#[test]
fn the_latest_written_files_are_followed_up_to_the_cap() {
    let mut r = rig();
    for i in 0..33 {
        let path = r.append(
            &format!("agent-{i:02}.jsonl"),
            &reply_line(&format!("m{i}"), RECENT, 1),
        );
        written_at(&path, NOW - 3_300 + i * 100);
    }
    r.poll(NOW);
    assert_eq!(r.subagents.files.len(), 32);
    assert_eq!(r.total(), 32);
    let oldest = r.dir.path().join("s1/subagents/agent-00.jsonl");
    assert!(!r.subagents.files.contains_key(&oldest));
}

#[test]
fn a_late_reply_is_counted_after_newer_files_crowded_its_file_out() {
    let mut r = rig();
    let slow = r.append("agent-slow.jsonl", &reply_line("a", RECENT, 1));
    written_at(&slow, NOW - 1_000);
    r.poll(NOW);
    for i in 0..MAX_FOLLOWED {
        r.append(&format!("agent-{i:02}.jsonl"), "x");
    }
    r.poll(NOW + 5_000);
    assert!(!r.subagents.files.contains_key(&slow));
    // Its reply lands stamped from before the rate's span.
    let late = reply_line("late", "2023-11-14T22:13:50.000Z", 600);
    r.append("agent-slow.jsonl", &late);
    written_at(&slow, NOW + 9_000);
    assert!(r.poll(NOW + 10_000));
    assert_eq!(r.total(), 601);
}

#[test]
fn the_place_in_a_crowded_out_file_is_held_while_it_could_still_be_kept() {
    let mut r = rig();
    let slow = r.append("agent-slow.jsonl", &reply_line("a", RECENT, 1));
    written_at(&slow, NOW - 1_000);
    r.poll(NOW);
    for i in 0..MAX_FOLLOWED {
        r.append(&format!("agent-{i:02}.jsonl"), "x");
    }
    r.poll(NOW + 5_000);
    r.poll(NOW + 599_000);
    assert_eq!(r.subagents.parked.keys().collect::<Vec<_>>(), [&slow]);
    r.poll(NOW + 604_000);
    assert!(r.subagents.parked.is_empty());
}

#[test]
fn a_file_followed_again_does_not_count_its_replies_twice() {
    let mut r = rig();
    let path = r.append("agent-a.jsonl", &reply_line("a", RECENT, 1));
    r.poll(NOW);
    written_at(&path, NOW - 700_000);
    r.poll(NOW + 5_000);
    assert!(r.subagents.files.is_empty());
    written_at(&path, NOW);
    assert!(!r.poll(NOW + 10_000));
    assert_eq!(r.subagents.files.len(), 1);
    assert_eq!(r.total(), 1);
}

#[test]
fn samples_leave_with_the_rate_span() {
    let mut r = rig();
    r.append("agent-a.jsonl", &reply_line("a", RECENT, 1));
    r.poll(NOW);
    r.poll(NOW + 49_999);
    assert_eq!(r.total(), 1);
    r.poll(NOW + 50_000);
    assert_eq!(r.output, []);
    // One already outside the span when its file is first followed is never added.
    r.append(
        "agent-b.jsonl",
        &reply_line("old", "2023-11-14T22:14:00.000Z", 2),
    );
    assert!(!r.poll(NOW + 55_000));
    assert_eq!(r.output, []);
}

#[test]
fn a_followed_file_is_kept_until_it_has_been_quiet_for_ten_minutes() {
    let mut r = rig();
    let path = r.append("agent-a.jsonl", &reply_line("a", RECENT, 1));
    r.poll(NOW);
    written_at(&path, NOW - 595_000);
    r.poll(NOW + 5_000);
    assert_eq!(r.subagents.files.len(), 1);
    written_at(&path, NOW - 590_001);
    r.poll(NOW + 10_000);
    assert!(r.subagents.files.is_empty());
}

#[test]
fn a_counted_reply_is_remembered_for_ten_minutes() {
    let mut r = rig();
    r.append("agent-a.jsonl", &reply_line("a", RECENT, 1));
    r.poll(NOW);
    r.poll(NOW + 589_999);
    assert_eq!(r.subagents.counted.len(), 1);
    r.poll(NOW + 590_000);
    assert!(r.subagents.counted.is_empty());
}

#[test]
fn the_subagent_folder_is_named_for_the_transcript() {
    assert_eq!(
        subagents_dir(Path::new("/work/p/s1.jsonl")),
        Path::new("/work/p/s1/subagents")
    );
}

#[test]
fn every_agent_transcript_is_listed_with_its_time_and_length_however_old() {
    let r = rig();
    let dir = r.dir.path().join("s1/subagents");
    let mut expected = Vec::new();
    for n in 0..=MAX_FOLLOWED {
        let path = r.append(&format!("agent-{n:02}.jsonl"), "x");
        written_at(&path, 1_000 + n as u64);
        expected.push((path, 1_000 + n as u64, 2));
    }
    let deep = r.append("workflows/run1/agent-deep.jsonl", "four");
    expected.push((deep, NOW, 5));
    r.append("workflows/run1/more/agent-too-deep.jsonl", "x");
    r.append("journal.jsonl", "x");
    r.append("agent-note.meta.json", "x");
    symlink(&expected[0].0, dir.join("agent-link.jsonl")).unwrap();
    let kept = (PathBuf::from("kept"), 1, 2);
    expected.push(kept.clone());
    expected.sort();
    let mut found = vec![kept];
    all_agent_files(&dir, &mut |s| found.push((s.path, s.at_ms, s.len)));
    found.sort();
    assert_eq!(found, expected);

    let mut none = Vec::new();
    all_agent_files(&r.dir.path().join("absent"), &mut |s| none.push(s));
    assert_eq!(none, []);
}

#[test]
fn a_folder_of_old_files_costs_a_share_of_its_files_at_each_scan() {
    let mut r = rig();
    let mut paths = Vec::new();
    for n in 0..60 {
        let path = r.append(&format!("agent-{n:02}.jsonl"), "x");
        written_at(&path, NOW - 3_600_000);
        paths.push(path);
    }
    r.poll(NOW);
    let first = r.subagents.tree.stats();
    let rounds = u64::try_from(ROUNDS).unwrap();
    for round in 1..=rounds {
        r.poll(NOW + SCAN_MS * round);
    }
    assert_eq!(
        r.subagents.tree.stats() - first,
        rounds + 60,
        "a folder each scan and every file once in a round"
    );
    assert!(r.subagents.files.is_empty());

    // An old agent that is resumed is followed within a round of scans.
    let mut at = NOW + SCAN_MS * (rounds + 1);
    written_at(&paths[41], at);
    for _ in 0..ROUNDS {
        at += SCAN_MS;
        r.poll(at);
    }
    assert_eq!(r.subagents.files.keys().collect::<Vec<_>>(), [&paths[41]]);
}

#[test]
fn the_newest_write_is_told_however_long_ago_it_was() {
    let mut r = rig();
    r.poll(NOW);
    assert_eq!(r.written_ms, None);
    let old = r.append("agent-a.jsonl", &reply_line("a", RECENT, 1));
    let older = r.append("workflows/wf/agent-b.jsonl", &reply_line("b", RECENT, 1));
    written_at(&old, NOW - 3_600_000);
    written_at(&older, NOW - 7_200_000);
    r.poll(NOW + SCAN_MS);
    assert_eq!(r.written_ms, Some(NOW - 3_600_000));
    fs::remove_file(&old).unwrap();
    r.poll(NOW + 2 * SCAN_MS);
    assert_eq!(r.written_ms, Some(NOW - 3_600_000), "it was seen");
}
