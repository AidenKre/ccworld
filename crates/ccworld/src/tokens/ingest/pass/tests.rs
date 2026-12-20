//! Tests for the locked pass: nothing written without data, a save and a resume, a lock that
//! is busy, another writer's save, a damaged file and a save that fails, all in a temporary
//! home.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use super::*;
use crate::testutil::TempDir;
use crate::tokens::ingest::tests::{big, line, sum, text};
use crate::tokens::ingest::{Collector, KEEP_MS};
use crate::tokens::{Label, Labels};

/// 2026-01-02T03:04:05Z in milliseconds, and a time long after the fixtures.
const T0: u64 = crate::tokens::ingest::tests::T0;
pub(super) const LATE: u64 = T0 + 10 * KEEP_MS;

pub(super) struct Home {
    _tmp: TempDir,
    pub(super) paths: Paths,
    uid: u32,
}

pub(super) fn home(tag: &str) -> Home {
    let tmp = TempDir::new(tag);
    let env = BTreeMap::from([("HOME".to_owned(), tmp.path().to_string_lossy().into_owned())]);
    let paths = Paths::from_env(&env).unwrap();
    let uid = fs::metadata(tmp.path()).unwrap().uid();
    Home {
        _tmp: tmp,
        paths,
        uid,
    }
}

impl Home {
    pub(super) fn transcript(&self, rel: &str, lines: &[String]) -> PathBuf {
        let path = self.paths.projects_dir().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text(lines)).unwrap();
        written_at_late(&path);
        path
    }

    pub(super) fn tokens_dir(&self) -> PathBuf {
        tokens_file::dir(&self.paths.state_dir)
    }

    pub(super) fn settings(&self, save_every_ms: u64) -> Settings<'_> {
        Settings {
            paths: &self.paths,
            uid: self.uid,
            lock_wait_ms: 0,
            save_every_ms,
            backfill: true,
        }
    }

    pub(super) fn run(&self, c: &mut Collector, budget: &Budget, now_ms: u64) -> io::Result<Pass> {
        c.run(&self.settings(0), budget, now_ms, &|_| Some(0), &|| 0)
    }
}

/// Dates the last write to a transcript at `LATE`, the time the passes are given, so that it
/// counts as written lately.
fn written_at_late(path: &Path) {
    File::open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_millis(LATE))
        .unwrap();
}

pub(super) fn append(path: &Path, more: &str) {
    crate::tokens::ingest::tests::append(path, more);
    written_at_late(path);
}

pub(super) fn fresh() -> Collector {
    Collector::new(History::default(), Ledger::default())
}

#[test]
fn with_no_transcripts_and_no_history_nothing_is_written() {
    let h = home("pass-nothing");
    let mut c = fresh();
    let pass = h.run(&mut c, &big(), LATE).unwrap();
    assert_eq!(pass.progress, Some(Progress::NoData));
    assert!(!pass.changed);
    assert!(!h.paths.state_dir.exists());
    fs::create_dir_all(h.paths.projects_dir().join("proj")).unwrap();
    h.run(&mut c, &big(), LATE).unwrap();
    assert!(!h.paths.state_dir.exists());
}

#[test]
fn a_pass_saves_and_a_restarted_one_resumes_without_counting_twice() {
    let h = home("pass-resume");
    let f1 = h.transcript("p/s1.jsonl", &[line("m1", 5), line("m2", 6)]);
    h.transcript("p/s2.jsonl", &[line("m3", 7)]);
    let tiny = Budget {
        bytes: 1,
        until_ms: u64::MAX,
    };
    let mut c = fresh();
    let first = h.run(&mut c, &tiny, LATE).unwrap();
    assert!(matches!(
        first.progress,
        Some(Progress::Reading { done: 1, found: 2 })
    ));
    assert!(first.changed);
    // Killed here: a new collector knows only the file.
    let mut c = fresh();
    let second = h.run(&mut c, &tiny, LATE).unwrap();
    assert_eq!(second.progress, Some(Progress::Ready));
    assert_eq!(
        sum(&c, "s1").counts.output + sum(&c, "s2").counts.output,
        18
    );
    assert!(c.history().backfill_done);
    // Everything is read: a third collector loads it and writes nothing.
    let stamp = tokens_file::stamp(&h.tokens_dir());
    let mut c = fresh();
    let third = h.run(&mut c, &big(), LATE).unwrap();
    assert_eq!(third.progress, Some(Progress::Ready));
    assert_eq!(
        sum(&c, "s1").counts.output + sum(&c, "s2").counts.output,
        18
    );
    assert_eq!(tokens_file::stamp(&h.tokens_dir()), stamp);
    assert_eq!(
        fs::metadata(h.tokens_dir().join("history.json"))
            .unwrap()
            .mode()
            & 0o777,
        0o600
    );
    // The same collector, a file that grew: saved again.
    append(&f1, &text(&[line("m4", 1)]));
    let grown = h.run(&mut c, &big(), LATE).unwrap();
    assert!(grown.changed);
    assert_ne!(tokens_file::stamp(&h.tokens_dir()), stamp);
}

#[test]
fn a_busy_lock_reads_nothing_and_says_so() {
    let h = home("pass-busy");
    h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let mut first = fresh();
    h.run(&mut first, &big(), LATE).unwrap();
    let held = tokens_file::lock(&h.tokens_dir(), h.uid, 0)
        .unwrap()
        .unwrap();
    let mut c = fresh();
    let pass = h.run(&mut c, &big(), LATE).unwrap();
    assert_eq!(
        pass,
        Pass {
            progress: None,
            changed: false
        }
    );
    assert!(c.history().sessions.is_empty());
    drop(held);
    assert!(h.run(&mut c, &big(), LATE).unwrap().progress.is_some());
}

#[test]
fn what_another_writer_saved_is_adopted_not_counted_again() {
    let h = home("pass-two");
    h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let mut a = fresh();
    h.run(&mut a, &big(), LATE).unwrap();
    h.transcript("p/s2.jsonl", &[line("m2", 6)]);
    let mut b = fresh();
    h.run(&mut b, &big(), LATE).unwrap();
    // A's view is stale: the file has B's save.
    let pass = h.run(&mut a, &big(), LATE).unwrap();
    assert!(pass.changed);
    assert_eq!(sum(&a, "s2").counts.output, 6);
    assert_eq!(sum(&a, "s1").counts.output, 5);
}

#[test]
fn a_damaged_history_is_set_aside_and_rebuilt_from_the_transcripts() {
    let h = home("pass-damaged");
    h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let mut first = fresh();
    h.run(&mut first, &big(), LATE).unwrap();
    fs::write(h.tokens_dir().join("history.json"), "{not json").unwrap();
    let mut c = fresh();
    let pass = h.run(&mut c, &big(), LATE).unwrap();
    assert_eq!(pass.progress, Some(Progress::Ready));
    assert_eq!(sum(&c, "s1").counts.output, 5);
    let aside: Vec<_> = fs::read_dir(h.tokens_dir())
        .unwrap()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("history.json.bad-")
        })
        .collect();
    assert_eq!(aside.len(), 1);
}

#[test]
fn old_hours_are_folded_into_days_only_once_every_file_is_read() {
    let h = home("pass-fold");
    h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    h.transcript("p/s2.jsonl", &[line("m2", 6)]);
    let later = T0 + 20 * 86_400_000;
    let tiny = Budget {
        bytes: 1,
        until_ms: u64::MAX,
    };
    let mut c = fresh();
    h.run(&mut c, &tiny, later).unwrap();
    assert!(c.history().sessions.values().all(|s| s.days.is_empty()));
    h.run(&mut c, &tiny, later).unwrap();
    assert!(
        c.history()
            .sessions
            .values()
            .all(|s| s.hours.is_empty() && s.days.len() == 1)
    );
    let mut again = fresh();
    h.run(&mut again, &big(), later).unwrap();
    assert!(
        again
            .history()
            .sessions
            .values()
            .all(|s| s.hours.is_empty())
    );
    assert_eq!(
        sum(&again, "s1").counts.output + sum(&again, "s2").counts.output,
        11
    );
}

#[test]
fn a_save_that_fails_keeps_the_totals_and_is_tried_again() {
    let h = home("pass-failing");
    let file = h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let mut c = fresh();
    h.run(&mut c, &big(), LATE).unwrap();
    append(&file, &text(&[line("m2", 6)]));
    fs::set_permissions(h.tokens_dir(), fs::Permissions::from_mode(0o500)).unwrap();
    let failed = h.run(&mut c, &big(), LATE);
    fs::set_permissions(h.tokens_dir(), fs::Permissions::from_mode(0o700)).unwrap();
    assert!(failed.is_err());
    assert_eq!(sum(&c, "s1").counts.output, 11);
    h.run(&mut c, &big(), LATE).unwrap();
    let mut other = fresh();
    h.run(&mut other, &big(), LATE).unwrap();
    assert_eq!(sum(&other, "s1").counts.output, 11);
}

#[test]
fn saves_are_spaced_and_a_flush_makes_the_held_back_one() {
    let h = home("pass-spaced");
    let file = h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let every = 30_000;
    let settings = h.settings(every);
    let run = |c: &mut Collector, now_ms: u64| {
        c.run(&settings, &big(), now_ms, &|_| Some(0), &|| 0)
            .unwrap()
    };
    let mut c = fresh();
    run(&mut c, LATE);
    let first = tokens_file::stamp(&h.tokens_dir());
    assert!(first.is_some());
    append(&file, &text(&[line("m2", 6)]));
    let held_back = run(&mut c, LATE + every - 1);
    assert!(held_back.changed);
    assert_eq!(tokens_file::stamp(&h.tokens_dir()), first);
    append(&file, &text(&[line("m3", 7)]));
    run(&mut c, LATE + every);
    assert_ne!(tokens_file::stamp(&h.tokens_dir()), first);
    // Flushed: what a later pass held back is saved, once, and only if nobody else saved.
    let saved = tokens_file::stamp(&h.tokens_dir());
    append(&file, &text(&[line("m4", 1)]));
    run(&mut c, LATE + every + 1);
    assert_eq!(tokens_file::stamp(&h.tokens_dir()), saved);
    c.flush(&settings, LATE + every + 2).unwrap();
    assert_ne!(tokens_file::stamp(&h.tokens_dir()), saved);
    let mut other = fresh();
    run(&mut other, LATE);
    assert_eq!(sum(&other, "s1").counts.output, 5 + 6 + 7 + 1);
}

#[test]
fn a_flush_drops_what_is_held_when_another_writer_has_saved() {
    let h = home("pass-flush-stale");
    let file = h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let settings = h.settings(30_000);
    let mut a = fresh();
    a.run(&settings, &big(), LATE, &|_| Some(0), &|| 0).unwrap();
    append(&file, &text(&[line("m2", 6)]));
    a.run(&settings, &big(), LATE, &|_| Some(0), &|| 0).unwrap();
    let mut b = fresh();
    h.run(&mut b, &big(), LATE).unwrap();
    let theirs = tokens_file::stamp(&h.tokens_dir());
    a.flush(&settings, LATE).unwrap();
    assert_eq!(tokens_file::stamp(&h.tokens_dir()), theirs);
    // A flush while the lock is busy waits for no one and does nothing.
    let held = tokens_file::lock(&h.tokens_dir(), h.uid, 0)
        .unwrap()
        .unwrap();
    a.flush(&settings, LATE).unwrap();
    b.flush(&settings, LATE).unwrap();
    drop(held);
}

#[test]
fn a_pass_that_may_not_backfill_reads_nothing_until_the_first_reading_is_made() {
    let h = home("pass-no-backfill");
    let file = h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let hasty = Settings {
        backfill: false,
        ..h.settings(0)
    };
    let mut c = fresh();
    let pass = c.run(&hasty, &big(), LATE, &|_| Some(0), &|| 0).unwrap();
    assert_eq!(pass.progress, Some(Progress::Reading { done: 0, found: 1 }));
    assert!(c.history().sessions.is_empty());
    assert!(!h.tokens_dir().join("history.json").exists());

    // Once a worker has read everything, the same settings keep the history up to date.
    let mut worker = fresh();
    h.run(&mut worker, &big(), LATE).unwrap();
    append(&file, &text(&[line("m2", 6)]));
    let mut hook = fresh();
    let pass = hook.run(&hasty, &big(), LATE, &|_| Some(0), &|| 0).unwrap();
    assert_eq!(pass.progress, Some(Progress::Ready));
    assert_eq!(sum(&hook, "s1").counts.output, 5 + 6);
}

fn named(name: &str) -> Label {
    Label {
        name: name.to_owned(),
        ..Label::default()
    }
}

fn keeper() -> Label {
    Label {
        keeper: true,
        ..Label::default()
    }
}

fn labels(of: &[(&str, Label)]) -> Labels {
    of.iter()
        .map(|(id, label)| ((*id).to_owned(), label.clone()))
        .collect()
}

/// The labels in the history file as it is saved now.
fn saved_label(h: &Home, session: &str) -> Label {
    let saved = tokens_file::read_saved(&h.tokens_dir()).unwrap();
    saved.sessions[session].label.clone()
}

#[test]
fn an_ended_session_and_an_ended_keeper_keep_their_labels_through_a_reload() {
    let h = home("pass-labels");
    h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    h.transcript("p/k.jsonl", &[line("m2", 6)]);
    let mut c = fresh();
    c.want_labels(labels(&[("s1", named("api")), ("k", keeper())]));
    h.run(&mut c, &big(), LATE).unwrap();
    // Both have ended: a collector started afresh is told of no live session.
    let mut c = fresh();
    h.run(&mut c, &big(), LATE).unwrap();
    let held = &c.history().sessions;
    assert_eq!(
        held["s1"].label,
        Label {
            name: "api".to_owned(),
            folder: "alpha".to_owned(),
            keeper: false,
        }
    );
    assert_eq!(
        held["k"].label,
        Label {
            name: String::new(),
            folder: "alpha".to_owned(),
            keeper: true,
        }
    );
    assert_eq!(saved_label(&h, "s1").name, "api");
    assert!(saved_label(&h, "k").keeper);
}

#[test]
fn a_rename_replaces_the_saved_name_and_an_empty_name_does_not() {
    let h = home("pass-rename");
    h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let mut c = fresh();
    c.want_labels(labels(&[("s1", named("api"))]));
    h.run(&mut c, &big(), LATE).unwrap();
    c.want_labels(labels(&[("s1", named(""))]));
    h.run(&mut c, &big(), LATE).unwrap();
    assert_eq!(saved_label(&h, "s1").name, "api");
    c.want_labels(labels(&[("s1", named("docs"))]));
    let pass = h.run(&mut c, &big(), LATE).unwrap();
    assert!(pass.changed);
    assert_eq!(saved_label(&h, "s1").name, "docs");
}

#[test]
fn a_name_is_saved_once_and_only_when_saves_are_due() {
    let h = home("pass-label-writes");
    h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let mut c = fresh();
    let spaced = h.settings(60_000);
    let run =
        |c: &mut Collector, now_ms| c.run(&spaced, &big(), now_ms, &|_| Some(0), &|| 0).unwrap();
    c.want_labels(labels(&[("s1", named("api"))]));
    run(&mut c, LATE);
    let first = tokens_file::stamp(&h.tokens_dir());
    assert_eq!(saved_label(&h, "s1").name, "api");
    // A rename waits for the next save that is due.
    c.want_labels(labels(&[("s1", named("docs"))]));
    assert!(run(&mut c, LATE + 1).changed);
    assert_eq!(tokens_file::stamp(&h.tokens_dir()), first);
    assert_eq!(saved_label(&h, "s1").name, "api");
    run(&mut c, LATE + 60_000);
    let second = tokens_file::stamp(&h.tokens_dir());
    assert_ne!(second, first);
    assert_eq!(saved_label(&h, "s1").name, "docs");
    // The same name at every later pass changes nothing and writes nothing.
    for n in 2..5 {
        c.want_labels(labels(&[("s1", named("docs"))]));
        let pass = run(&mut c, LATE + 60_000 * n);
        assert!(!pass.changed);
        assert_eq!(tokens_file::stamp(&h.tokens_dir()), second);
    }
}

#[test]
fn a_label_for_a_session_with_no_totals_adds_no_session() {
    let h = home("pass-label-silent");
    h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let mut c = fresh();
    c.want_labels(labels(&[("s1", named("api")), ("quiet", named("new"))]));
    h.run(&mut c, &big(), LATE).unwrap();
    let saved = tokens_file::read_saved(&h.tokens_dir()).unwrap();
    assert_eq!(saved.sessions.keys().collect::<Vec<_>>(), ["s1"]);
}

#[test]
fn a_reload_that_fails_has_let_the_old_ledger_go_and_counts_nothing_twice() {
    let h = home("pass-reload-fails");
    h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let mut c = fresh();
    h.run(&mut c, &big(), LATE).unwrap();
    let file = h.tokens_dir().join("history.json");
    // A link to itself cannot be read.
    fs::remove_file(&file).unwrap();
    symlink("history.json", &file).unwrap();
    assert!(h.run(&mut c, &big(), LATE).is_err());
    assert_eq!(c.ledger(), &Ledger::default());
    assert_eq!(sum(&c, "s1").counts.output, 5, "still there to be shown");
    c.flush(&h.settings(0), LATE).unwrap();
    assert!(fs::symlink_metadata(&file).unwrap().is_symlink());
    // With no file either, what is shown must not be added to from an empty ledger.
    fs::remove_file(&file).unwrap();
    h.run(&mut c, &big(), LATE).unwrap();
    assert_eq!(sum(&c, "s1").counts.output, 5);
    assert_eq!(c.ledger().cursors().len(), 1);
}
