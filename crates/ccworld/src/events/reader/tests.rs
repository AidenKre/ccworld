//! Tests for `EventReader`, on files built in a temporary directory; `prune_dir`'s are in
//! `prune`.

use super::*;
use crate::events::encode;
use crate::testutil::TempDir;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::time::Duration;

mod debug_log;
mod prune;

/// A fixed "now" well past the epoch, so ages below it are representable.
const NOW: u64 = 1_700_000_000_000;

fn line(session: &str, ts: u64, event: &str) -> String {
    encode(&EventLine {
        ts_ms: ts,
        event: event.into(),
        session_id: session.to_string(),
        ..EventLine::default()
    })
}

fn append(path: &Path, text: &str) {
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    f.write_all(text.as_bytes()).unwrap();
}

fn touch(path: &Path, ms: u64) {
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_millis(ms))
        .unwrap();
}

fn live(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|s| (*s).to_string()).collect()
}

fn names(events: &[EventLine]) -> Vec<String> {
    events.iter().map(|e| e.event.name().to_string()).collect()
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| (*x).to_string()).collect()
}

#[test]
fn two_files_merge_by_ts_and_equal_ts_keep_append_order() {
    let d = TempDir::new("er");
    let a = d.path().join("a.jsonl");
    let b = d.path().join("b.jsonl");
    append(
        &a,
        &(line("a", 10, "a1") + &line("a", 30, "a2") + &line("a", 30, "a3")),
    );
    append(&b, &(line("b", 20, "b1") + &line("b", 5, "b0")));
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    let got = r.poll(NOW, &live(&["a", "b"]));
    assert_eq!(names(&got), s(&["b0", "a1", "b1", "a2", "a3"]));
    let seqs: Vec<u64> = got.iter().map(|e| e.seq).collect();
    assert_eq!(seqs, vec![4, 0, 3, 1, 2]);
    assert_eq!(got[0].session_id, "b");
    assert_eq!(r.tracked(), 2);
}

#[test]
fn seq_keeps_counting_across_polls() {
    let d = TempDir::new("er");
    let a = d.path().join("a.jsonl");
    append(&a, &(line("a", 1, "x") + &line("a", 1, "y")));
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    let first = r.poll(NOW, &live(&["a"]));
    assert_eq!(first.iter().map(|e| e.seq).collect::<Vec<_>>(), vec![0, 1]);
    append(&a, &(line("a", 1, "z") + &line("a", 1, "w")));
    let second = r.poll(NOW + 200, &live(&["a"]));
    assert_eq!(names(&second), s(&["z", "w"]));
    assert_eq!(second.iter().map(|e| e.seq).collect::<Vec<_>>(), vec![2, 3]);
}

#[test]
fn a_partial_last_line_appears_only_after_its_newline() {
    let d = TempDir::new("er");
    let a = d.path().join("a.jsonl");
    let whole = line("a", 7, "Stop");
    let (head, rest) = whole.split_at(10);
    append(&a, &(line("a", 6, "first") + head));
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    assert_eq!(names(&r.poll(NOW, &live(&["a"]))), s(&["first"]));
    assert_eq!(names(&r.poll(NOW + 200, &live(&["a"]))), s(&[]));
    append(&a, rest);
    assert_eq!(names(&r.poll(NOW + 400, &live(&["a"]))), s(&["Stop"]));
}

#[test]
fn undecodable_too_long_and_foreign_lines_are_skipped() {
    let d = TempDir::new("er");
    let a = d.path().join("a.jsonl");
    let longest = {
        let base = line("a", 2, "kept");
        let pad = MAX_LINE - 1 - (base.len() - 1) - ",\"x\":\"\"".len();
        format!(
            "{},\"x\":\"{}\"}}\n",
            base.strip_suffix("}\n").unwrap(),
            "p".repeat(pad)
        )
    };
    assert_eq!(longest.len(), MAX_LINE);
    let too_long = {
        let base = line("a", 3, "dropped");
        let pad = MAX_LINE - (base.len() - 1) - ",\"x\":\"\"".len();
        format!(
            "{},\"x\":\"{}\"}}\n",
            base.strip_suffix("}\n").unwrap(),
            "p".repeat(pad)
        )
    };
    assert_eq!(too_long.len(), MAX_LINE + 1);
    let text = String::from("not json\n")
        + &line("b", 1, "other session")
        + &line("", 1, "no session")
        + &longest
        + &too_long
        + &line("a", 4, "last");
    append(&a, &text);
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    assert_eq!(names(&r.poll(NOW, &live(&["a"]))), s(&["kept", "last"]));
}

#[test]
fn replay_window_applies_only_to_files_present_at_the_first_poll() {
    let d = TempDir::new("er");
    let a = d.path().join("a.jsonl");
    let old = line("a", 1, "old");
    let recent = line("a", 2, "recent");
    append(&a, &(old.clone() + &recent));
    let mut r = EventReader::new(d.path().to_path_buf(), recent.len() as u64);
    assert_eq!(names(&r.poll(NOW, &live(&["a", "b"]))), s(&["recent"]));
    let b = d.path().join("b.jsonl");
    append(&b, &(line("b", 3, "b-old") + &line("b", 4, "b-new")));
    assert_eq!(
        names(&r.poll(NOW + DISCOVER_MS, &live(&["a", "b"]))),
        s(&["b-old", "b-new"])
    );
}

#[test]
fn a_file_found_at_the_first_poll_but_read_later_still_starts_in_the_window() {
    let d = TempDir::new("er");
    let a = d.path().join("a.jsonl");
    let recent = line("a", 2, "recent");
    append(&a, &(line("a", 1, "old") + &recent));
    touch(&a, NOW - RECENT_MS - 1);
    let mut r = EventReader::new(d.path().to_path_buf(), recent.len() as u64);
    assert_eq!(names(&r.poll(NOW, &live(&[]))), s(&[]));
    assert_eq!(names(&r.poll(NOW + 200, &live(&["a"]))), s(&["recent"]));
}

#[test]
fn a_new_file_is_found_only_once_the_discovery_interval_has_passed() {
    let d = TempDir::new("er");
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    assert_eq!(names(&r.poll(NOW, &live(&["a"]))), s(&[]));
    append(&d.path().join("a.jsonl"), &line("a", 1, "hello"));
    assert_eq!(names(&r.poll(NOW + DISCOVER_MS - 1, &live(&["a"]))), s(&[]));
    assert_eq!(r.tracked(), 0);
    assert_eq!(
        names(&r.poll(NOW + DISCOVER_MS, &live(&["a"]))),
        s(&["hello"])
    );
    assert_eq!(r.tracked(), 1);
}

#[test]
fn discovery_is_timed_from_the_last_scan_not_the_first() {
    let d = TempDir::new("er");
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    r.poll(NOW, &live(&[]));
    r.poll(NOW + DISCOVER_MS, &live(&[]));
    append(&d.path().join("a.jsonl"), &line("a", 1, "hello"));
    assert_eq!(
        names(&r.poll(NOW + 2 * DISCOVER_MS - 1, &live(&["a"]))),
        s(&[])
    );
    assert_eq!(
        names(&r.poll(NOW + 2 * DISCOVER_MS, &live(&["a"]))),
        s(&["hello"])
    );
}

#[test]
fn a_second_poll_at_the_same_time_does_not_scan() {
    let d = TempDir::new("er");
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    r.poll(NOW, &live(&[]));
    append(&d.path().join("a.jsonl"), &line("a", 1, "hello"));
    assert_eq!(names(&r.poll(NOW, &live(&["a"]))), s(&[]));
    assert_eq!(r.tracked(), 0);
}

#[test]
fn a_clock_that_goes_back_triggers_a_scan() {
    let d = TempDir::new("er");
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    r.poll(NOW, &live(&[]));
    append(&d.path().join("a.jsonl"), &line("a", 1, "hello"));
    assert_eq!(names(&r.poll(NOW - 1, &live(&["a"]))), s(&["hello"]));
    assert_eq!(r.tracked(), 1);
}

#[test]
fn files_of_sessions_not_live_are_read_only_while_recently_modified() {
    let d = TempDir::new("er");
    let stale = d.path().join("stale.jsonl");
    let edge = d.path().join("edge.jsonl");
    let fresh = d.path().join("fresh.jsonl");
    let future = d.path().join("future.jsonl");
    let held = d.path().join("held.jsonl");
    append(&stale, &line("stale", 1, "stale"));
    append(&edge, &line("edge", 2, "edge"));
    append(&fresh, &line("fresh", 3, "fresh"));
    append(&future, &line("future", 4, "future"));
    append(&held, &line("held", 5, "held"));
    touch(&stale, NOW - RECENT_MS - 1);
    touch(&edge, NOW - RECENT_MS);
    touch(&fresh, NOW - RECENT_MS + 1);
    touch(&future, NOW + 60_000);
    touch(&held, NOW - RECENT_MS - 1);
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    let got = r.poll(NOW, &live(&["held"]));
    assert_eq!(names(&got), s(&["edge", "fresh", "future", "held"]));
    assert_eq!(r.tracked(), 5);
}

#[test]
fn a_refreshed_mtime_makes_a_stale_file_readable_again() {
    let d = TempDir::new("er");
    let a = d.path().join("a.jsonl");
    append(&a, &line("a", 1, "one"));
    touch(&a, NOW - RECENT_MS - 1);
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    assert_eq!(names(&r.poll(NOW, &live(&[]))), s(&[]));
    append(&a, &line("a", 2, "two"));
    touch(&a, NOW + 500);
    assert_eq!(names(&r.poll(NOW + 500, &live(&[]))), s(&[]));
    assert_eq!(
        names(&r.poll(NOW + DISCOVER_MS, &live(&[]))),
        s(&["one", "two"])
    );
}

#[test]
fn rotation_returns_every_line_once_in_order() {
    let d = TempDir::new("er");
    let a = d.path().join("a.jsonl");
    append(&a, &line("a", 1, "l1"));
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    assert_eq!(names(&r.poll(NOW, &live(&["a"]))), s(&["l1"]));
    append(&a, &(line("a", 2, "l2") + &line("a", 3, "l3")));
    fs::rename(&a, d.path().join("a.jsonl.1")).unwrap();
    append(&a, &(line("a", 4, "l4") + &line("a", 5, "l5")));
    assert_eq!(
        names(&r.poll(NOW + 200, &live(&["a"]))),
        s(&["l2", "l3", "l4", "l5"])
    );
    assert_eq!(names(&r.poll(NOW + DISCOVER_MS, &live(&["a"]))), s(&[]));
}

#[test]
fn a_rotation_seen_mid_way_by_discovery_still_drains_the_old_file() {
    let d = TempDir::new("er");
    let a = d.path().join("a.jsonl");
    append(&a, &line("a", 1, "l1"));
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    r.poll(NOW, &live(&["a"]));
    append(&a, &line("a", 2, "l2"));
    fs::rename(&a, d.path().join("a.jsonl.1")).unwrap();
    assert_eq!(names(&r.poll(NOW + DISCOVER_MS, &live(&["a"]))), s(&[]));
    assert_eq!(r.tracked(), 1);
    append(&a, &line("a", 3, "l3"));
    assert_eq!(
        names(&r.poll(NOW + DISCOVER_MS + 200, &live(&["a"]))),
        s(&["l2", "l3"])
    );
}

#[test]
fn a_rotated_file_alone_is_not_tailed() {
    let d = TempDir::new("er");
    append(&d.path().join("a.jsonl.1"), &line("a", 1, "old"));
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    assert_eq!(names(&r.poll(NOW, &live(&["a"]))), s(&[]));
    assert_eq!(r.tracked(), 0);
}

#[test]
fn only_regular_files_with_valid_ids_are_tailed() {
    let d = TempDir::new("er");
    append(&d.path().join("bad id.jsonl"), &line("bad id", 1, "x"));
    append(&d.path().join(".jsonl"), &line("", 1, "x"));
    append(&d.path().join("a.json"), &line("a", 1, "x"));
    append(&d.path().join("a.jsonl.tmp"), &line("a", 1, "x"));
    fs::create_dir(d.path().join("dir.jsonl")).unwrap();
    append(&d.path().join("target"), &line("link", 1, "x"));
    std::os::unix::fs::symlink(d.path().join("target"), d.path().join("link.jsonl")).unwrap();
    append(&d.path().join("ok.jsonl"), &line("ok", 1, "ok"));
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    let all = live(&["bad id", "", "a", "dir", "link", "ok"]);
    assert_eq!(names(&r.poll(NOW, &all)), s(&["ok"]));
    assert_eq!(r.tracked(), 1);
}

#[test]
fn a_missing_directory_gives_nothing() {
    let d = TempDir::new("er");
    let mut r = EventReader::new(d.path().join("absent"), 1 << 20);
    assert_eq!(names(&r.poll(NOW, &live(&["a"]))), s(&[]));
    assert_eq!(r.tracked(), 0);
}

#[test]
fn a_deleted_file_is_forgotten() {
    let d = TempDir::new("er");
    let a = d.path().join("a.jsonl");
    let b = d.path().join("b.jsonl");
    append(&a, &line("a", 1, "a"));
    append(&b, &line("b", 1, "b"));
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    r.poll(NOW, &live(&["a", "b"]));
    assert_eq!(r.tracked(), 2);
    fs::remove_file(&a).unwrap();
    r.poll(NOW + DISCOVER_MS, &live(&["a", "b"]));
    assert_eq!(r.tracked(), 1);
}

#[test]
fn a_file_that_reappears_after_being_forgotten_is_read_from_its_start() {
    let d = TempDir::new("er");
    let a = d.path().join("a.jsonl");
    append(&a, &line("a", 1, "old"));
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    assert_eq!(names(&r.poll(NOW, &live(&["a"]))), s(&["old"]));
    // A listing that still names the file keeps its offset: nothing is read twice.
    assert_eq!(names(&r.poll(NOW + DISCOVER_MS, &live(&["a"]))), s(&[]));
    fs::remove_file(&a).unwrap();
    r.poll(NOW + 2 * DISCOVER_MS, &live(&["a"]));
    assert_eq!(r.tracked(), 0);
    append(&a, &(line("a", 2, "new1") + &line("a", 3, "new2")));
    assert_eq!(
        names(&r.poll(NOW + 3 * DISCOVER_MS, &live(&["a"]))),
        s(&["new1", "new2"])
    );
    assert_eq!(r.tracked(), 1);
}

#[test]
fn a_thousand_short_lived_files_leave_only_the_live_ones_tracked() {
    let d = TempDir::new("er");
    append(&d.path().join("keep.jsonl"), &line("keep", 1, "k"));
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    let mut now = NOW;
    r.poll(now, &live(&["keep"]));
    for batch in 0..10 {
        let paths: Vec<PathBuf> = (0..100)
            .map(|i| d.path().join(format!("s{batch}-{i}.jsonl")))
            .collect();
        for p in &paths {
            append(p, "");
        }
        now += DISCOVER_MS;
        r.poll(now, &live(&["keep"]));
        assert_eq!(r.tracked(), 101);
        for p in &paths {
            fs::remove_file(p).unwrap();
        }
    }
    now += DISCOVER_MS;
    r.poll(now, &live(&["keep"]));
    assert_eq!(r.tracked(), 1);
}

#[test]
fn a_poll_reads_at_most_the_cap_from_one_file() {
    let d = TempDir::new("er");
    let a = d.path().join("a.jsonl");
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    r.poll(NOW, &live(&["a"]));
    let one = line("a", 1, &"e".repeat(100));
    let four_mib = 4 * 1024 * 1024;
    let count = four_mib / one.len() + 10;
    append(&a, &one.repeat(count));
    let first = r.poll(NOW + DISCOVER_MS, &live(&["a"])).len();
    assert!(first < count, "read {first} of {count} in one poll");
    assert!(first >= count - 11, "read only {first} of {count}");
    let second = r.poll(NOW + DISCOVER_MS + 200, &live(&["a"])).len();
    assert_eq!(first + second, count);
}

#[test]
fn the_constants_hold_the_specified_values() {
    assert_eq!(
        (DISCOVER_MS, RECENT_MS, READ_CAP),
        (1_000, 600_000, 4 << 20)
    );
}

#[test]
fn a_failed_first_listing_keeps_the_replay_window_for_the_first_good_one() {
    let d = TempDir::new("er");
    let dir = d.path().join("events");
    fs::write(&dir, "a file where the directory should be").unwrap();
    let recent = line("a", 2, "recent");
    let mut r = EventReader::new(dir.clone(), recent.len() as u64);
    assert_eq!(names(&r.poll(NOW, &live(&["a"]))), s(&[]));
    fs::remove_file(&dir).unwrap();
    fs::create_dir(&dir).unwrap();
    append(&dir.join("a.jsonl"), &(line("a", 1, "old") + &recent));
    assert_eq!(
        names(&r.poll(NOW + DISCOVER_MS, &live(&["a"]))),
        s(&["recent"])
    );
}

#[test]
fn a_listing_that_misses_both_names_mid_rotation_keeps_the_tail() {
    let d = TempDir::new("er");
    let a = d.path().join("a.jsonl");
    append(&a, &line("a", 1, "l1"));
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    r.poll(NOW, &live(&["a"]));
    append(&a, &line("a", 2, "l2"));
    fs::rename(&a, d.path().join("a.jsonl.1")).unwrap();
    append(&a, &line("a", 3, "l3"));
    r.begin_scan();
    r.end_scan();
    assert_eq!(r.tracked(), 1);
    assert_eq!(names(&r.poll(NOW + 200, &live(&["a"]))), s(&["l2", "l3"]));
}

#[test]
fn a_listing_that_misses_a_file_still_there_keeps_its_tail() {
    let d = TempDir::new("er");
    let a = d.path().join("a.jsonl");
    append(&a, &line("a", 1, "l1"));
    let mut r = EventReader::new(d.path().to_path_buf(), 1 << 20);
    r.poll(NOW, &live(&["a"]));
    append(&a, &line("a", 2, "l2"));
    r.begin_scan();
    r.end_scan();
    assert_eq!(r.tracked(), 1);
    assert_eq!(names(&r.poll(NOW + 200, &live(&["a"]))), s(&["l2"]));
}
