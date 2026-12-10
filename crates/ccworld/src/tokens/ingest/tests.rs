//! Tests for reading transcripts into the history: listing, the order of reading and
//! forgetting, kept readers, budgets, replaced and vanished files, on transcripts written by
//! hand in temporary directories.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::testutil::TempDir;
use crate::tokens::{Label, Ledger, Tally, id_hash};

/// 2026-01-02T03:04:05Z in milliseconds: the time every fixture line carries.
pub(crate) const T0: u64 = 1_767_323_045_000;

/// A time far after every file below, so no reader is kept for age.
const LATE: u64 = T0 + 10 * KEEP_MS;

/// One assistant line of reply `id` with `output` tokens, written in the project `/work/alpha`.
pub(crate) fn line(id: &str, output: u64) -> String {
    format!(
        r#"{{"type":"assistant","cwd":"/work/alpha","timestamp":"2026-01-02T03:04:05.000Z","message":{{"id":"{id}","usage":{{"input_tokens":1,"cache_creation_input_tokens":2,"cache_read_input_tokens":30,"output_tokens":{output}}}}}}}"#
    )
}

/// The lines as a file's text.
pub(crate) fn text(lines: &[String]) -> String {
    lines.iter().flat_map(|l| [l.as_str(), "\n"]).collect()
}

pub(crate) fn append(path: &Path, more: &str) {
    let mut file = OpenOptions::new().append(true).open(path).unwrap();
    file.write_all(more.as_bytes()).unwrap();
}

/// A budget that reads everything.
pub(crate) fn big() -> Budget {
    Budget {
        bytes: u64::MAX / 2,
        until_ms: u64::MAX,
    }
}

/// A cycle over what `projects` lists now.
pub(crate) fn cycle(c: &mut Collector, projects: &Path, budget: &Budget, now_ms: u64) -> Cycle {
    c.cycle(&scan(projects), budget, now_ms, &|| 0)
}

pub(crate) fn collector() -> Collector {
    Collector::new(History::default(), Ledger::default())
}

/// The sum of the session's buckets.
pub(crate) fn sum(c: &Collector, session: &str) -> Tally {
    let mut sum = Tally::default();
    if let Some(s) = c.history().sessions.get(session) {
        s.hours
            .values()
            .chain(s.days.values())
            .for_each(|t| sum.add(t));
    }
    sum
}

fn all(c: &Collector) -> Tally {
    let mut all = Tally::default();
    for id in c.history().sessions.keys() {
        all.add(&sum(c, id));
    }
    all
}

#[test]
fn a_missing_or_empty_projects_directory_is_no_data() {
    let tmp = TempDir::new("ing-empty");
    let mut c = collector();
    let missing = cycle(&mut c, &tmp.path().join("nope"), &big(), LATE);
    assert_eq!(missing.progress, Progress::NoData);
    assert!(!missing.dirty && !missing.totals_changed);
    fs::create_dir(tmp.path().join("projects")).unwrap();
    let empty = cycle(&mut c, &tmp.path().join("projects"), &big(), LATE);
    assert_eq!(empty.progress, Progress::NoData);
    assert!(!c.history().backfill_done);
}

#[test]
fn scan_lists_sessions_and_agent_files_with_their_session() {
    let tmp = TempDir::new("ing-scan");
    tmp.write("p/proj1/s1.jsonl", &text(&[line("m1", 5)]));
    tmp.write("p/proj1/notes.txt", "x");
    tmp.write(
        "p/proj1/s1/subagents/agent-a.jsonl",
        &text(&[line("m2", 7)]),
    );
    tmp.write("p/proj2/s2/subagents/workflows/w/agent-b.jsonl", "");
    tmp.write("p/stray.jsonl", "");
    let mut files = scan(&tmp.path().join("p"));
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let shape: Vec<(&str, bool, u64)> = files
        .iter()
        .map(|f| (f.session.as_str(), f.subagent, f.len))
        .collect();
    assert_eq!(shape.len(), 3);
    assert!(shape.contains(&("s1", false, text(&[line("m1", 5)]).len() as u64)));
    assert!(shape.contains(&("s1", true, text(&[line("m2", 7)]).len() as u64)));
    assert!(shape.contains(&("s2", true, 0)));
    assert!(files.iter().all(|f| f.mtime_ms > 0));
}

#[test]
fn a_first_read_counts_every_reply_once_and_is_ready() {
    let tmp = TempDir::new("ing-first");
    tmp.write("p/a/s1.jsonl", &text(&[line("m1", 5), line("m2", 6)]));
    tmp.write("p/a/s1/subagents/agent-x.jsonl", &text(&[line("m3", 7)]));
    tmp.write("p/b/s2.jsonl", &text(&[line("m4", 1)]));
    let mut c = collector();
    let first = cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    assert_eq!(first.progress, Progress::Ready);
    assert!(first.totals_changed && first.dirty);
    assert_eq!(first.reach, Reach::Whole);
    assert!(c.history().backfill_done);
    assert_eq!(sum(&c, "s1").counts.output, 18);
    assert_eq!(sum(&c, "s1").subagent_output, 7);
    assert_eq!(sum(&c, "s2").counts.output, 1);
    assert_eq!(c.history().sessions["s1"].label.folder, "alpha");
    let again = cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    assert_eq!(again.progress, Progress::Ready);
    assert!(!again.dirty && !again.totals_changed);
    assert_eq!(all(&c).counts.output, 19);
}

#[test]
fn a_file_is_current_only_when_length_and_time_are_those_read_to_the_end() {
    let tmp = TempDir::new("ing-current");
    tmp.write("p/a/s1.jsonl", &text(&[line("m1", 5)]));
    let mut c = collector();
    let meta = scan(&tmp.path().join("p")).remove(0);
    assert!(!c.current(&meta));
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    assert!(c.current(&meta));
    let (longer, newer) = (
        FileMeta {
            len: meta.len + 1,
            ..meta.clone()
        },
        FileMeta {
            mtime_ms: meta.mtime_ms + 1,
            ..meta.clone()
        },
    );
    assert!(!c.current(&longer) && !c.current(&newer));
    let again = cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    assert!(!again.dirty);
    assert_eq!(again.progress, Progress::Ready);
}

#[test]
fn a_file_that_grows_after_being_read_adds_only_its_new_lines() {
    let tmp = TempDir::new("ing-grow");
    let file = tmp.write("p/a/s1.jsonl", &text(&[line("m1", 5)]));
    let mut c = collector();
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    append(&file, &text(&[line("m2", 6)]));
    let grown = cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    assert!(grown.totals_changed && grown.dirty);
    assert_eq!(sum(&c, "s1").counts.output, 11);
    // A half-written line waits for its end.
    let whole = line("m3", 9);
    let (start, end) = whole.split_at(40);
    append(&file, start);
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    assert_eq!(sum(&c, "s1").counts.output, 11);
    append(&file, &format!("{end}\n"));
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    assert_eq!(sum(&c, "s1").counts.output, 20);
}

#[test]
fn a_file_deleted_between_listing_and_reading_is_skipped_and_counts_as_done() {
    let tmp = TempDir::new("ing-vanish");
    let gone = tmp.write("p/a/s1.jsonl", &text(&[line("m1", 5)]));
    tmp.write("p/a/s2.jsonl", &text(&[line("m2", 6)]));
    let listing = scan(&tmp.path().join("p"));
    fs::remove_file(gone).unwrap();
    let mut c = collector();
    let done = c.cycle(&listing, &big(), LATE, &|| 0);
    assert_eq!(done.progress, Progress::Ready);
    assert_eq!(sum(&c, "s2").counts.output, 6);
    assert_eq!(sum(&c, "s1").counts.output, 0);
}

#[test]
fn an_unreadable_file_counts_as_done_so_that_reading_reaches_ready() {
    let tmp = TempDir::new("ing-unreadable");
    let hidden = tmp.write("p/a/s1.jsonl", &text(&[line("m1", 5)]));
    tmp.write("p/a/s2.jsonl", &text(&[line("m2", 6)]));
    fs::set_permissions(&hidden, fs::Permissions::from_mode(0o000)).unwrap();
    let mut c = collector();
    let done = cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    fs::set_permissions(&hidden, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(done.progress, Progress::Ready);
    assert_eq!(all(&c).counts.output, 6);
}

#[test]
fn a_budget_smaller_than_one_line_still_reads_a_line_and_stops_before_the_next_file() {
    let tmp = TempDir::new("ing-tiny");
    tmp.write("p/a/s1.jsonl", &text(&[line("m1", 5), line("m2", 6)]));
    tmp.write("p/a/s2.jsonl", &text(&[line("m3", 7)]));
    let tiny = Budget {
        bytes: 5,
        until_ms: u64::MAX,
    };
    let mut c = collector();
    let first = cycle(&mut c, &tmp.path().join("p"), &tiny, LATE);
    assert_eq!(first.progress, Progress::Reading { done: 1, found: 2 });
    assert!(first.reach == Reach::Partial && first.totals_changed);
    assert!([7, 11].contains(&all(&c).counts.output));
    let second = cycle(&mut c, &tmp.path().join("p"), &tiny, LATE);
    assert_eq!(second.progress, Progress::Ready);
    assert_eq!(all(&c).counts.output, 18);
    assert!(c.history().backfill_done);
}

#[test]
fn the_clock_stops_new_files_after_the_first() {
    let tmp = TempDir::new("ing-clock");
    tmp.write("p/a/s1.jsonl", &text(&[line("m1", 5)]));
    tmp.write("p/a/s2.jsonl", &text(&[line("m2", 6)]));
    let late = Budget {
        bytes: u64::MAX / 2,
        until_ms: 10,
    };
    let mut c = collector();
    let listing = scan(&tmp.path().join("p"));
    let first = c.cycle(&listing, &late, LATE, &|| 11);
    assert_eq!(first.progress, Progress::Reading { done: 1, found: 2 });
    let second = c.cycle(&listing, &late, LATE, &|| 9);
    assert_eq!(second.progress, Progress::Ready);
}

#[test]
fn the_scan_time_stat_is_saved_only_once_the_file_is_read_to_its_end() {
    let tmp = TempDir::new("ing-stat");
    // Over 4 MiB: a pass reads that much of one file at most.
    let pad = "x".repeat(1200);
    let lines: Vec<String> = (0..4000)
        .map(|n| {
            line(&format!("m{n}"), 1).replace("\"type\"", &format!("\"pad\":\"{pad}\",\"type\""))
        })
        .collect();
    let file = tmp.write("p/a/s1.jsonl", &text(&lines));
    let tiny = Budget {
        bytes: 1,
        until_ms: u64::MAX,
    };
    let mut c = collector();
    let first = cycle(&mut c, &tmp.path().join("p"), &tiny, LATE);
    let at = c.ledger().cursors()[&file].at.clone();
    assert_eq!(first.progress, Progress::Reading { done: 0, found: 1 });
    assert_eq!((at.len, at.mtime_ms), (0, 0));
    assert!(at.offset > 0 && at.ino != 0);
    let counted = sum(&c, "s1").counts.output;
    assert!(counted > 0 && counted < 4000);
    let second = cycle(&mut c, &tmp.path().join("p"), &tiny, LATE);
    let at = c.ledger().cursors()[&file].at.clone();
    assert_eq!(second.progress, Progress::Ready);
    assert_eq!(at.len, fs::metadata(&file).unwrap().len());
    assert_eq!(sum(&c, "s1").counts.output, 4000);
}

#[test]
fn a_copy_is_read_before_its_original_is_forgotten_so_nothing_is_counted_twice() {
    let tmp = TempDir::new("ing-fork");
    let a = tmp.write("p/a/sa.jsonl", &text(&[line("m1", 5), line("m2", 6)]));
    let mut first = collector();
    cycle(&mut first, &tmp.path().join("p"), &big(), LATE);
    // ccworld is off: B is copied from A and grows, then A is deleted.
    let b = tmp.write(
        "p/a/sb.jsonl",
        &text(&[line("m1", 5), line("m2", 6), line("m3", 7)]),
    );
    fs::remove_file(&a).unwrap();
    let mut c = Collector::new(first.history().clone(), first.ledger().clone());
    let done = cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    assert_eq!(done.reach, Reach::Pruned);
    assert_eq!(all(&c).counts.output, 5 + 6 + 7);
    assert!(c.ledger().cursors().contains_key(&b) && !c.ledger().cursors().contains_key(&a));
    assert!(c.ledger().seen(id_hash("m1")));
}

#[test]
fn nothing_is_forgotten_until_every_changed_file_is_read() {
    let tmp = TempDir::new("ing-forget-late");
    let a = tmp.write("p/a/sa.jsonl", &text(&[line("m1", 5)]));
    let mut first = collector();
    cycle(&mut first, &tmp.path().join("p"), &big(), LATE);
    fs::remove_file(&a).unwrap();
    tmp.write("p/a/sb.jsonl", &text(&[line("m1", 5)]));
    tmp.write("p/a/sc.jsonl", &text(&[line("m1", 5), line("m2", 6)]));
    let tiny = Budget {
        bytes: 1,
        until_ms: u64::MAX,
    };
    let mut c = Collector::new(first.history().clone(), first.ledger().clone());
    let cut = cycle(&mut c, &tmp.path().join("p"), &tiny, LATE);
    assert_eq!(cut.reach, Reach::Partial);
    assert!(c.ledger().cursors().contains_key(&a));
    let rest = cycle(&mut c, &tmp.path().join("p"), &tiny, LATE);
    assert_eq!(rest.reach, Reach::Pruned);
    assert_eq!(all(&c).counts.output, 11);
}

#[test]
fn a_file_missing_from_the_listing_but_still_there_keeps_its_cursor() {
    let tmp = TempDir::new("ing-present");
    let a = tmp.write("p/a/sa.jsonl", &text(&[line("m1", 5)]));
    let b = tmp.write("p/a/sb.jsonl", &text(&[line("m2", 6)]));
    let mut c = collector();
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    fs::remove_file(&b).unwrap();
    let listing: Vec<FileMeta> = scan(&tmp.path().join("p"))
        .into_iter()
        .filter(|f| f.path != a)
        .collect();
    assert_eq!(listing.len(), 0);
    // A is there but was not listed, B is gone: only B is forgotten.
    let done = c.cycle(&listing, &big(), LATE, &|| 0);
    assert_eq!(done.reach, Reach::Pruned);
    assert!(c.ledger().cursors().contains_key(&a));
    assert!(!c.ledger().cursors().contains_key(&b));
    assert_eq!(done.progress, Progress::Ready);
}

#[test]
fn a_later_line_of_a_reply_tops_it_up_while_the_reader_is_kept() {
    let tmp = TempDir::new("ing-topup");
    let file = tmp.write("p/a/s1.jsonl", &text(&[line("m1", 5)]));
    let now = scan(&tmp.path().join("p"))[0].mtime_ms + 1_000;
    let touch = |c: &mut Collector| cycle(c, &tmp.path().join("p"), &big(), now);
    let mut c = collector();
    touch(&mut c);
    assert_eq!(c.live.len(), 1);
    append(&file, &text(&[line("m1", 9)]));
    touch(&mut c);
    assert_eq!(sum(&c, "s1").counts.output, 9);
    assert_eq!(sum(&c, "s1").counted, 0);
    // Once the file has been quiet for ten minutes the reader goes, and a restart cannot top up.
    let quiet = now + 2 * KEEP_MS;
    cycle(&mut c, &tmp.path().join("p"), &big(), quiet);
    assert!(c.live.is_empty());
}

#[test]
fn a_replaced_file_starts_over_and_its_first_reply_is_not_judged_again() {
    let tmp = TempDir::new("ing-replaced");
    let file = tmp.write("p/a/s1.jsonl", &text(&[line("m1", 5), line("m2", 6)]));
    let mut c = collector();
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    assert_eq!(sum(&c, "s1").counted, 1);
    // Another file moved over it: new inode, and longer than the offset was.
    let other = tmp.write(
        "p/a/new.tmp",
        &text(&[line("m9", 1), line("m1", 5), line("m2", 6), line("m8", 2)]),
    );
    fs::rename(other, &file).unwrap();
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    // m9 is the new file's first request, so it is not judged; m8 is.
    assert_eq!(sum(&c, "s1").counts.output, 5 + 6 + 1 + 2);
    assert_eq!(sum(&c, "s1").counted, 2);
}

#[test]
fn a_truncated_file_is_read_from_its_start_and_known_replies_are_not_recounted() {
    let tmp = TempDir::new("ing-truncated");
    let file = tmp.write(
        "p/a/s1.jsonl",
        &text(&[line("m1", 5), line("m2", 6), line("m3", 7)]),
    );
    let mut c = collector();
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    fs::write(&file, text(&[line("m1", 5), line("m4", 8)])).unwrap();
    let done = cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    assert_eq!(done.progress, Progress::Ready);
    assert_eq!(sum(&c, "s1").counts.output, 5 + 6 + 7 + 8);
}

#[test]
fn a_session_name_survives_the_folder_read_from_a_transcript() {
    let tmp = TempDir::new("ing-name");
    tmp.write("p/a/s1.jsonl", &text(&[line("m1", 5)]));
    let mut c = collector();
    let mut history = History::default();
    history.label(
        "s1",
        Label {
            name: "docs".to_owned(),
            ..Label::default()
        },
    );
    c.replace(history, Ledger::default());
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    let label = &c.history().sessions["s1"].label;
    assert_eq!(
        (label.name.as_str(), label.folder.as_str()),
        ("docs", "alpha")
    );
}

#[test]
fn replies_judged_cold_are_told_from_the_first_request() {
    let tmp = TempDir::new("ing-cold");
    tmp.write(
        "p/a/s1.jsonl",
        &text(&[line("m1", 5), line("m2", 6), line("m3", 7)]),
    );
    let mut c = collector();
    cycle(&mut c, &tmp.path().join("p"), &big(), LATE);
    let total = sum(&c, "s1");
    assert_eq!((total.counted, total.cold), (2, 0));
}
