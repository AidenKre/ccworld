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
use crate::tokens::{Label, Labels};

const QUICK: Timing = Timing {
    backfill_nap: Duration::from_millis(5),
    idle_nap: Duration::from_millis(20),
    live_nap: Duration::from_millis(5),
    send_every: Duration::from_millis(0),
    save_backfill: Duration::from_millis(0),
    save_live: Duration::from_millis(0),
    date_retry: Duration::from_millis(30),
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
    // The worker sends a snapshot every pass, so a wait bounded only per snapshot never ends
    // when the one wanted never comes; it ran into the mutation run's 445 s timeout.
    let deadline = Instant::now() + WAIT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let snapshot = feed
            .snapshots
            .recv_timeout(left)
            .expect("the snapshot wanted in time");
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
fn a_snapshot_leaves_out_the_detail_the_saved_file_keeps() {
    let (_tmp, paths, uid) = home("worker-detail");
    transcript(&paths, "p/s1.jsonl", &[line("m1", 5), line("m2", 6)]);
    let mut feed = started(&paths, uid, None);
    let ready = until(&feed, |s| s.progress == Progress::Ready);
    feed.finish();
    assert_eq!(output(&ready), 11);
    let shown = ready.history.sessions.values();
    assert!(shown.into_iter().all(|s| s.hour_detail.is_empty()));
    let saved =
        crate::claude::tokens_file::read_saved(&crate::claude::tokens_file::dir(&paths.state_dir));
    let saved = saved.unwrap();
    let requests: u64 = saved
        .sessions
        .values()
        .flat_map(|s| s.hour_detail.values())
        .map(|d| d.requests)
        .sum();
    assert_eq!(requests, 2);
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

#[test]
fn passes_that_cannot_run_back_off_to_the_idle_sleep() {
    let t = Timing {
        backfill_nap: Duration::from_millis(50),
        idle_nap: Duration::from_secs(10),
        ..QUICK
    };
    let reading = Some(Progress::Reading { done: 1, found: 9 });
    assert_eq!(t.nap(reading, 0), Duration::from_millis(50));
    assert_eq!(t.nap(Some(Progress::Ready), 0), Duration::from_secs(10));
    assert_eq!(t.nap(None, 0), Duration::from_millis(50));
    let naps: Vec<Duration> = (1..=9).map(|n| t.nap(None, n)).collect();
    assert_eq!(naps[0], Duration::from_millis(100));
    assert_eq!(naps[1], Duration::from_millis(200));
    assert!(naps.windows(2).all(|w| w[0] <= w[1]));
    assert_eq!(naps[8], Duration::from_secs(10), "capped at the idle sleep");
    assert_eq!(t.nap(None, u32::MAX), Duration::from_secs(10));
    // Over a minute of passes that cannot run: a handful, not twenty a second.
    let (mut spent, mut passes) = (Duration::ZERO, 0);
    while spent < Duration::from_secs(60) {
        passes += 1;
        spent += t.nap(None, passes);
    }
    assert!(passes < 20, "{passes}");
}

#[test]
fn the_failure_count_grows_on_a_failed_or_busy_pass_and_resets_on_a_pass_that_read() {
    let reading = Some(Progress::Reading { done: 1, found: 2 });
    for progress in [None, reading, Some(Progress::Ready), Some(Progress::NoData)] {
        assert_eq!(failures_after(2, true, progress), 3, "failed: {progress:?}");
    }
    assert_eq!(failures_after(0, false, None), 1, "busy");
    assert_eq!(failures_after(7, false, None), 8, "busy again");
    for progress in [reading, Some(Progress::Ready), Some(Progress::NoData)] {
        assert_eq!(failures_after(5, false, progress), 0, "read: {progress:?}");
    }
    assert_eq!(failures_after(u32::MAX, true, None), u32::MAX);
}

#[test]
fn a_save_that_fails_at_the_first_pass_still_gives_the_screen_its_totals() {
    let (_tmp, paths, uid) = home("worker-first-save");
    transcript(&paths, "p/s1.jsonl", &[line("m1", 5)]);
    // A private folder that cannot be written in, with the lock file already there.
    let dir = crate::claude::tokens_file::dir(&paths.state_dir);
    fs::create_dir_all(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(dir.join("lock"), "").unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
    let mut feed = started(&paths, uid, None);
    let snapshot = until(&feed, |s| output(s) == 5);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    feed.finish();
    assert_eq!(snapshot.progress, Progress::Ready);
}

#[test]
fn a_date_that_fails_settles_nothing_and_is_asked_again_later() {
    let (tmp, paths, uid) = home("worker-date-fails");
    let lines: Vec<String> = (0..12)
        .map(|n| line(&format!("m{n}"), 1).replace("2026-01-02", &format!("2026-01-{:02}", n + 1)))
        .collect();
    transcript(&paths, "p/s1.jsonl", &lines);
    let broken = tmp.path().join("broken");
    fs::write(&broken, "").unwrap();
    let date = tmp.path().join("date");
    fs::write(
        &date,
        format!(
            "#!/bin/sh\n[ -e {} ] && exit 1\necho +0000\n",
            broken.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&date, fs::Permissions::from_mode(0o700)).unwrap();
    let mut feed = started(&paths, uid, Some(date));
    let before = until(&feed, |s| s.progress == Progress::Ready);
    let days: usize = before.history.sessions.values().map(|s| s.days.len()).sum();
    assert_eq!(days, 0, "no offset known, so nothing folded");
    assert_eq!(output(&before), 12);
    fs::remove_file(&broken).unwrap();
    let after = until(&feed, |s| {
        s.history.sessions.values().any(|h| !h.days.is_empty())
    });
    feed.finish();
    assert_eq!(output(&after), 12);
    assert!(after.history.sessions.values().all(|s| s.hours.is_empty()));
}

#[test]
fn names_and_the_keeper_given_to_the_feed_are_saved_and_shown_after_a_restart() {
    let (_tmp, paths, uid) = home("worker-labels");
    transcript(&paths, "p/s1.jsonl", &[line("m1", 5)]);
    transcript(&paths, "p/k.jsonl", &[line("m2", 6)]);
    let mut feed = started(&paths, uid, None);
    feed.label(Labels::from([
        (
            "s1".to_owned(),
            Label {
                name: "api".to_owned(),
                ..Label::default()
            },
        ),
        (
            "k".to_owned(),
            Label {
                keeper: true,
                ..Label::default()
            },
        ),
    ]));
    let labelled = |s: &Snapshot| {
        let sessions = &s.history.sessions;
        sessions.get("s1").is_some_and(|s| s.label.name == "api")
            && sessions.get("k").is_some_and(|s| s.label.keeper)
    };
    until(&feed, labelled);
    feed.finish();
    // Both sessions have ended; the next ccworld is told nothing of them.
    let mut feed = started(&paths, uid, None);
    let reloaded = until(&feed, |s| s.progress == Progress::Ready);
    assert!(labelled(&reloaded), "{:?}", reloaded.history.sessions);
    feed.finish();
}

#[test]
fn a_reply_written_to_a_live_transcript_is_shown_without_waiting_for_a_whole_pass() {
    assert_eq!(Timing::DEFAULT.live_nap, Duration::from_secs(1));
    let (_tmp, paths, uid) = home("worker-live");
    let file = transcript(&paths, "p/s1.jsonl", &[line("m1", 5)]);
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
    // The next whole pass is an hour away: only a look at the live files can read this.
    feed.watch(LiveSessions::from([("s1".to_owned(), Some(file.clone()))]));
    append(&file, &text(&[line("m2", 6)]));
    let grown = until(&feed, |s| output(s) == 11);
    feed.finish();
    assert_eq!(grown.progress, Progress::Ready);
}

/// A worker whose saves all fail, with `s1` live and `s2` not, its whole passes 400 ms apart.
struct FailingSaves {
    _tmp: TempDir,
    dir: PathBuf,
    feed: Feed,
    live: PathBuf,
    other: PathBuf,
    written: u32,
}

impl FailingSaves {
    fn new(tag: &str) -> FailingSaves {
        let (tmp, paths, uid) = home(tag);
        let live = transcript(&paths, "p/s1.jsonl", &[line("m1", 5)]);
        let other = transcript(&paths, "p/s2.jsonl", &[line("m2", 6)]);
        let timing = Timing {
            idle_nap: Duration::from_millis(400),
            ..QUICK
        };
        let feed = Worker {
            timing,
            ..Worker::new(paths.clone(), uid, None)
        }
        .start();
        until(&feed, |s| s.progress == Progress::Ready);
        let dir = crate::claude::tokens_file::dir(&paths.state_dir);
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
        feed.watch(LiveSessions::from([("s1".to_owned(), Some(live.clone()))]));
        FailingSaves {
            _tmp: tmp,
            dir,
            feed,
            live,
            other,
            written: 0,
        }
    }

    /// Writes a reply to the live transcript every 10 ms until `span` is over or a snapshot
    /// for which `done` holds arrives. How many snapshots came, and whether that one did.
    fn write(&mut self, span: Duration, done: impl Fn(&Snapshot) -> bool) -> (usize, bool) {
        let deadline = Instant::now() + span;
        let mut seen = 0;
        while Instant::now() < deadline {
            self.written += 1;
            let id = format!("live{}", self.written);
            append(&self.live, &text(&[line(&id, 1)]));
            std::thread::sleep(Duration::from_millis(10));
            for snapshot in self.feed.snapshots.try_iter() {
                seen += 1;
                if done(&snapshot) {
                    return (seen, true);
                }
            }
        }
        (seen, false)
    }

    /// Lets the saves succeed again, so that the folder can be removed, and stops the worker.
    fn finish(mut self) {
        fs::set_permissions(&self.dir, fs::Permissions::from_mode(0o700)).unwrap();
        self.feed.finish();
    }
}

fn session_output(s: &Snapshot, id: &str) -> u64 {
    s.history.sessions.get(id).map_or(0, |session| {
        session.hours.values().map(|t| t.counts.output).sum()
    })
}

#[test]
fn a_live_session_does_not_put_off_the_whole_pass_while_saves_fail() {
    let mut worker = FailingSaves::new("worker-save-starves");
    // Long enough for the back-off to reach the idle sleep.
    worker.write(Duration::from_secs(1), |_| false);
    // Only a whole pass reads the transcript of a session that is not live.
    append(&worker.other, &text(&[line("m3", 1000)]));
    let (_, counted) = worker.write(Duration::from_secs(10), |s| session_output(s, "s2") == 1006);
    worker.finish();
    assert!(
        counted,
        "no whole pass while the live transcript was written"
    );
}

#[test]
fn a_save_that_keeps_failing_is_not_retried_at_each_look_at_a_live_file() {
    let mut worker = FailingSaves::new("worker-save-retries");
    worker.write(Duration::from_secs(1), |_| false);
    worker.feed.snapshots.try_iter().for_each(drop);
    // A failed pass sends a snapshot, so their count bounds the saves tried: at most one for
    // each idle sleep of 400 ms.
    let (passes, _) = worker.write(Duration::from_secs(2), |_| false);
    worker.finish();
    assert!((1..=8).contains(&passes), "{passes}");
}

#[test]
fn the_history_is_saved_every_two_minutes_once_read_and_never_less_often_than_five() {
    let t = Timing::DEFAULT;
    assert_eq!(t.save_live, Duration::from_secs(120));
    assert!(t.save_live <= Duration::from_secs(300));
    assert!(t.save_backfill < t.save_live);
}

#[test]
fn the_spare_copy_of_the_snapshot_is_let_go_thirty_seconds_after_the_last_send() {
    assert!(!spare_unused(None));
    assert!(!spare_unused(Some(Duration::from_secs(29))));
    assert!(spare_unused(Some(Duration::from_secs(30))));
    assert!(spare_unused(Some(Duration::from_secs(300))));
}
