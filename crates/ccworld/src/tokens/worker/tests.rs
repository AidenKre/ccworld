//! Tests for the worker thread: what its first snapshot says, that a new line is reported,
//! that `date` runs once for each instant, and that stopping does not wait out a nap. All in
//! a temporary home, with timing of a few milliseconds.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};

use super::*;
use crate::testutil::TempDir;
use crate::tokens::ingest::tests::{append, line, text};

const QUICK: Timing = Timing {
    backfill_nap: Duration::from_millis(5),
    idle_nap: Duration::from_millis(20),
    send_every: Duration::from_millis(0),
    save_backfill: Duration::from_millis(0),
    save_live: Duration::from_millis(0),
};

const WAIT: Duration = Duration::from_secs(20);

fn home(tag: &str) -> (TempDir, Paths, u32) {
    let tmp = TempDir::new(tag);
    let env = BTreeMap::from([("HOME".to_owned(), tmp.path().to_string_lossy().into_owned())]);
    let paths = Paths::from_env(&env).unwrap();
    let uid = fs::metadata(tmp.path()).unwrap().uid();
    (tmp, paths, uid)
}

fn transcript(paths: &Paths, rel: &str, lines: &[String]) -> std::path::PathBuf {
    let path = paths.projects_dir().join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text(lines)).unwrap();
    path
}

fn started(paths: &Paths, uid: u32, date: Option<PathBuf>) -> Feed {
    Worker {
        timing: QUICK,
        ..Worker::new(paths.clone(), uid, date)
    }
    .start()
}

/// The next snapshot for which `done` holds.
fn until(feed: &Feed, done: impl Fn(&Snapshot) -> bool) -> Snapshot {
    loop {
        let snapshot = feed
            .snapshots
            .recv_timeout(WAIT)
            .expect("a snapshot in time");
        if done(&snapshot) {
            return snapshot;
        }
    }
}

fn output(s: &Snapshot) -> u64 {
    s.history
        .sessions
        .values()
        .flat_map(|s| s.hours.values().chain(s.days.values()))
        .map(|t| t.counts.output)
        .sum()
}

#[test]
fn the_first_snapshot_says_there_is_no_data_and_nothing_is_written() {
    let (_tmp, paths, uid) = home("worker-nodata");
    let mut feed = started(&paths, uid, None);
    let first = until(&feed, |_| true);
    assert_eq!(first.progress, Progress::NoData);
    assert!(first.history.sessions.is_empty() && first.earliest_s.is_none());
    feed.finish();
    assert!(!paths.state_dir.exists());
}

#[test]
fn transcripts_are_read_in_the_background_and_a_new_line_is_reported() {
    let (_tmp, paths, uid) = home("worker-reads");
    let file = transcript(&paths, "p/s1.jsonl", &[line("m1", 5), line("m2", 6)]);
    let mut feed = started(&paths, uid, None);
    let ready = until(&feed, |s| s.progress == Progress::Ready);
    assert_eq!(output(&ready), 11);
    assert!(ready.history.backfill_done);
    assert!(ready.earliest_s.is_some());
    append(&file, &text(&[line("m3", 9)]));
    let grown = until(&feed, |s| output(s) == 20);
    assert_eq!(grown.progress, Progress::Ready);
    feed.finish();
}

#[test]
fn a_feed_with_nothing_new_has_nothing_to_give() {
    let (_tmp, paths, uid) = home("worker-latest");
    transcript(&paths, "p/s1.jsonl", &[line("m1", 5)]);
    let mut feed = started(&paths, uid, None);
    until(&feed, |s| s.progress == Progress::Ready);
    feed.finish();
    while feed.latest().is_some() {}
    assert!(feed.latest().is_none());
}

#[test]
fn date_runs_once_for_each_instant_however_many_passes_ask() {
    let (tmp, paths, uid) = home("worker-date");
    // Hours far older than the fold's cutoff, a day apart: every pass asks about them again.
    let lines: Vec<String> = (0..12)
        .map(|n| line(&format!("m{n}"), 1).replace("2026-01-02", &format!("2026-01-{:02}", n + 1)))
        .collect();
    transcript(&paths, "p/s1.jsonl", &lines);
    let log = tmp.path().join("date.log");
    let date = tmp.path().join("date");
    fs::write(
        &date,
        format!("#!/bin/sh\necho \"$@\" >> {}\necho +0000\n", log.display()),
    )
    .unwrap();
    fs::set_permissions(&date, fs::Permissions::from_mode(0o700)).unwrap();
    let mut feed = started(&paths, uid, Some(date));
    until(&feed, |s| s.progress == Progress::Ready);
    // More passes, every 20 ms.
    std::thread::sleep(Duration::from_millis(400));
    feed.finish();
    let asked = fs::read_to_string(&log).unwrap();
    let calls: Vec<&str> = asked.lines().collect();
    let distinct: BTreeSet<&str> = calls.iter().copied().collect();
    assert!(calls.len() >= 12, "{calls:?}");
    assert_eq!(calls.len(), distinct.len(), "{calls:?}");
}

#[test]
fn finishing_does_not_wait_out_the_nap() {
    let (_tmp, paths, uid) = home("worker-stop");
    transcript(&paths, "p/s1.jsonl", &[line("m1", 5)]);
    let slow = Timing {
        idle_nap: Duration::from_secs(3600),
        ..QUICK
    };
    let mut feed = Worker {
        timing: slow,
        ..Worker::new(paths.clone(), uid, None)
    }
    .start();
    until(&feed, |s| s.progress == Progress::Ready);
    feed.finish();
    assert!(!matches!(
        feed.snapshots.recv_timeout(WAIT),
        Err(RecvTimeoutError::Timeout)
    ));
}

#[test]
fn snapshots_wait_for_the_interval_between_them() {
    let (_tmp, paths, uid) = home("worker-throttle");
    let file = transcript(&paths, "p/s1.jsonl", &[line("m1", 5)]);
    let spaced = Timing {
        send_every: Duration::from_millis(600),
        ..QUICK
    };
    let mut feed = Worker {
        timing: spaced,
        ..Worker::new(paths.clone(), uid, None)
    }
    .start();
    until(&feed, |s| s.progress == Progress::Ready);
    let at = Instant::now();
    append(&file, &text(&[line("m2", 6)]));
    let next = until(&feed, |s| output(s) == 11);
    assert!(
        at.elapsed() >= Duration::from_millis(500),
        "{:?}",
        at.elapsed()
    );
    assert_eq!(next.progress, Progress::Ready);
    feed.finish();
}

#[test]
fn saves_held_back_for_spacing_are_made_when_the_worker_stops() {
    let (_tmp, paths, uid) = home("worker-flush");
    let file = transcript(&paths, "p/s1.jsonl", &[line("m1", 5)]);
    let spaced = Timing {
        save_live: Duration::from_secs(3600),
        ..QUICK
    };
    let mut feed = Worker {
        timing: spaced,
        ..Worker::new(paths.clone(), uid, None)
    }
    .start();
    until(&feed, |s| s.progress == Progress::Ready);
    append(&file, &text(&[line("m2", 6)]));
    until(&feed, |s| output(s) == 11);
    feed.finish();
    // A second worker starts from the file alone, and finds both replies already counted.
    let mut next = started(&paths, uid, None);
    let first = until(&next, |s| s.progress == Progress::Ready);
    next.finish();
    assert_eq!(output(&first), 11);
}
