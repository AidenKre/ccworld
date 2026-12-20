//! Tests for the looks at the live sessions' files between the passes over the whole tree,
//! and for how often those passes look at a quiet file, each inside its own `TempDir` with
//! the time passed in.

use std::fs::{self, File};
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use super::*;
use crate::claude::transcript::tree::{ROUNDS, SWEEP_MS};
use crate::paths::Paths;
use crate::testutil::TempDir;
use crate::tokens::ingest::Progress;
use crate::tokens::ingest::tests::{T0, append, big, collector, line, sum, text};

/// The time the first passes are given.
const NOW: u64 = T0 + 6_000_000;

struct Home {
    dir: TempDir,
    paths: Paths,
    uid: u32,
}

fn home(tag: &str) -> Home {
    let dir = TempDir::new(tag);
    let env = BTreeMap::from([("HOME".to_owned(), dir.path().to_string_lossy().into_owned())]);
    let paths = Paths::from_env(&env).unwrap();
    let uid = fs::metadata(dir.path()).unwrap().uid();
    fs::create_dir_all(paths.projects_dir()).unwrap();
    Home { dir, paths, uid }
}

/// Dates the last write to `path` at `ms`.
fn written(path: &Path, ms: u64) {
    File::open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_millis(ms))
        .unwrap();
}

/// Appends a reply to the transcript at `path`, written at `ms`.
fn reply(path: &Path, id: &str, output: u64, ms: u64) {
    append(path, &text(&[line(id, output)]));
    written(path, ms);
}

impl Home {
    /// The transcript at `rel` below the projects folder with one reply, written at `ms`.
    fn transcript(&self, rel: &str, id: &str, output: u64, ms: u64) -> PathBuf {
        let path = self.paths.projects_dir().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "").unwrap();
        reply(&path, id, output, ms);
        path
    }

    fn settings(&self) -> Settings<'_> {
        Settings {
            paths: &self.paths,
            uid: self.uid,
            lock_wait_ms: 0,
            save_every_ms: 0,
            backfill: true,
        }
    }

    /// A pass over the whole tree at `now_ms`.
    fn whole(&self, c: &mut Collector, now_ms: u64) {
        c.run(&self.settings(), &big(), now_ms, &|_| Some(0), &|| 0)
            .unwrap();
    }

    /// A look at the live sessions' files at `now_ms`; whether anything was read.
    fn look(&self, c: &mut Collector, now_ms: u64) -> bool {
        c.run_live(&self.settings(), &big(), now_ms, &|_| Some(0), &|| 0)
            .unwrap()
            .is_some()
    }

    fn watch(&self, c: &mut Collector, live: &[(&str, &Path)], now_ms: u64) {
        let live = live
            .iter()
            .map(|&(id, path)| (id.to_owned(), Some(path.to_path_buf())))
            .collect();
        c.watch_live(&self.paths.projects_dir(), &live, now_ms);
    }
}

fn output(c: &Collector, session: &str) -> u64 {
    sum(c, session).counts.output
}

#[test]
fn a_reply_written_to_a_live_transcript_is_read_by_the_next_look_and_counted_once() {
    let h = home("watch-main");
    let main = h.transcript("p/s1.jsonl", "m1", 5, NOW);
    let mut c = collector();
    h.watch(&mut c, &[("s1", &main)], NOW);
    assert!(c.watching());
    assert!(!h.look(&mut c, NOW), "nothing before the first whole pass");
    h.whole(&mut c, NOW);
    assert!(!h.look(&mut c, NOW), "nothing has changed");
    reply(&main, "m2", 6, NOW + 500);
    let pass = c
        .run_live(&h.settings(), &big(), NOW + 1_000, &|_| Some(0), &|| 0)
        .unwrap()
        .unwrap();
    assert_eq!(pass.progress, Some(Progress::Ready));
    assert!(pass.changed);
    assert_eq!(output(&c, "s1"), 11);
    assert!(!h.look(&mut c, NOW + 2_000));
    h.whole(&mut c, NOW + 3_000);
    assert_eq!(output(&c, "s1"), 11);
    assert_eq!(c.ledger().cursors().len(), 1);
}

#[test]
fn new_agent_files_of_a_live_session_are_read_by_the_next_look() {
    let h = home("watch-agents");
    let main = h.transcript("p/s1.jsonl", "m1", 5, NOW);
    let mut c = collector();
    h.whole(&mut c, NOW);
    h.watch(&mut c, &[("s1", &main)], NOW);
    assert!(!h.look(&mut c, NOW));
    let first = h.transcript("p/s1/subagents/agent-a.jsonl", "a1", 7, NOW);
    assert!(h.look(&mut c, NOW + 1_000));
    assert_eq!(output(&c, "s1"), 12);
    h.transcript("p/s1/subagents/workflows/r1/agent-b.jsonl", "b1", 9, NOW);
    assert!(h.look(&mut c, NOW + 2_000));
    assert_eq!(output(&c, "s1"), 21);
    reply(&first, "a2", 1, NOW + 2_500);
    assert!(h.look(&mut c, NOW + 3_000));
    assert_eq!(output(&c, "s1"), 22);
    h.whole(&mut c, NOW + 4_000);
    assert_eq!(output(&c, "s1"), 22);
    assert_eq!(c.ledger().cursors().len(), 3);
}

#[test]
fn a_session_that_left_is_looked_at_a_while_and_then_once_in_full() {
    let h = home("watch-left");
    let main = h.transcript("p/s1.jsonl", "m1", 5, NOW);
    let agent = h.transcript("p/s1/subagents/agent-a.jsonl", "a1", 7, NOW - 3_600_000);
    let mut c = collector();
    h.whole(&mut c, NOW);
    h.watch(&mut c, &[("s1", &main)], NOW);
    assert!(!h.look(&mut c, NOW));
    let left = NOW + 1_000;
    h.watch(&mut c, &[], left);
    // The quiet agent file is written with its old time, which only a look at every file
    // finds.
    reply(&agent, "a2", 100, NOW - 1_800_000);
    reply(&main, "m2", 6, left);
    assert!(h.look(&mut c, left + LINGER_MS - 1));
    assert_eq!(output(&c, "s1"), 18);
    assert!(c.watching());
    assert!(h.look(&mut c, left + LINGER_MS));
    assert_eq!(output(&c, "s1"), 118);
    assert!(!c.watching());
    reply(&main, "m3", 1, left + LINGER_MS);
    assert!(!h.look(&mut c, left + LINGER_MS + 1_000));
}

#[test]
fn a_session_that_comes_back_in_time_is_not_forgotten() {
    let h = home("watch-back");
    let main = h.transcript("p/s1.jsonl", "m1", 5, NOW);
    let mut c = collector();
    h.whole(&mut c, NOW);
    h.watch(&mut c, &[("s1", &main)], NOW);
    h.watch(&mut c, &[], NOW + 1_000);
    h.watch(&mut c, &[("s1", &main)], NOW + 2_000);
    assert!(!h.look(&mut c, NOW + 10 * LINGER_MS));
    assert!(c.watching());
}

#[test]
fn a_look_does_not_follow_a_link_that_the_listing_does_not() {
    let h = home("watch-links");
    let main = h.transcript("p/s1.jsonl", "m1", 5, NOW);
    let other = h.transcript("p/s2.jsonl", "m2", 6, NOW);
    let outside = h.dir.write("away/agent-a.jsonl", &text(&[line("a1", 7)]));
    written(&outside, NOW);
    let away = outside.parent().unwrap().to_path_buf();
    let mut c = collector();
    h.whole(&mut c, NOW);
    h.watch(&mut c, &[("s1", &main), ("s2", &other)], NOW);
    // One session's `subagents` folder is a link, and the other's whole folder is.
    fs::create_dir_all(h.paths.projects_dir().join("p/s1")).unwrap();
    symlink(&away, h.paths.projects_dir().join("p/s1/subagents")).unwrap();
    let folder = h.dir.path().join("folder");
    fs::create_dir_all(folder.join("subagents")).unwrap();
    fs::copy(&outside, folder.join("subagents/agent-b.jsonl")).unwrap();
    written(&folder.join("subagents/agent-b.jsonl"), NOW);
    symlink(&folder, h.paths.projects_dir().join("p/s2")).unwrap();
    assert!(!h.look(&mut c, NOW + 1_000));
    let linked = h.paths.projects_dir().join("p/s3.jsonl");
    symlink(&outside, &linked).unwrap();
    h.watch(&mut c, &[("s3", &linked)], NOW + 2_000);
    assert!(!h.look(&mut c, NOW + 2_000));
}

#[test]
fn a_transcript_is_looked_for_where_the_listing_has_it() {
    let projects = Path::new("/h/.claude/projects");
    let at = |path: &str| placed(projects, Path::new(path));
    let want = Some((
        PathBuf::from("/h/.claude/projects/p/s1.jsonl"),
        "s1".to_owned(),
    ));
    assert_eq!(at("/h/.claude/projects/p/s1.jsonl"), want);
    assert_eq!(at("/elsewhere/real/p/s1.jsonl"), want);
    assert_eq!(at("/h/.claude/projects/p/s1.txt"), None);
    assert_eq!(at("s1.jsonl"), None);
}

#[test]
fn a_quiet_file_of_a_live_session_is_seen_in_a_round_and_any_other_within_the_hour() {
    let h = home("watch-sweep");
    let old = NOW - 3_600_000;
    let live = h.transcript("p/s1.jsonl", "m1", 1, old);
    let gone = h.transcript("p/s2.jsonl", "m2", 1, old);
    let agent = h.transcript("p/s1/subagents/agent-a.jsonl", "a1", 1, old);
    let other = h.transcript("p/s2/subagents/agent-b.jsonl", "b1", 1, old);
    let mut c = collector();
    // Said before the first pass: from the first look on, `s2` is nobody's.
    let mut ids = LiveSessions::new();
    ids.insert("s1".to_owned(), None);
    c.watch_live(&h.paths.projects_dir(), &ids, NOW);
    assert!(!c.watching(), "no transcript is named");
    h.whole(&mut c, NOW);
    for (path, id) in [(&live, "m3"), (&gone, "m4"), (&agent, "a2"), (&other, "b2")] {
        reply(path, id, 10, NOW);
    }
    for _ in 0..ROUNDS {
        h.whole(&mut c, NOW);
    }
    assert_eq!(output(&c, "s1"), 22);
    assert_eq!(output(&c, "s2"), 2, "not yet");
    for look in 1..=SWEEP_MS / 10_000 {
        h.whole(&mut c, NOW + look * 10_000);
    }
    assert_eq!(output(&c, "s2"), 22);
}

#[test]
fn the_quiet_files_of_a_session_still_watched_are_owned() {
    let mut watch = Watch::default();
    let projects = Path::new("/h/projects");
    let mut live = LiveSessions::new();
    // The transcript may be named for another id than the session's.
    live.insert("id".to_owned(), Some(projects.join("p/name.jsonl")));
    watch.set(projects, &live, NOW);
    let both = BTreeSet::from(["id".to_owned(), "name".to_owned()]);
    assert_eq!(watch.owned(), both);
    watch.set(projects, &LiveSessions::new(), NOW + 1);
    assert_eq!(watch.owned(), BTreeSet::from(["name".to_owned()]));
}

#[test]
fn a_history_saved_by_another_is_taken_by_a_look_which_then_waits_for_a_whole_pass() {
    let h = home("watch-stale");
    let main = h.transcript("p/s1.jsonl", "m1", 5, NOW);
    let mut c = collector();
    h.watch(&mut c, &[("s1", &main)], NOW);
    h.whole(&mut c, NOW);
    assert!(c.settled());
    h.transcript("p/s2.jsonl", "m2", 6, NOW);
    let mut other = collector();
    h.whole(&mut other, NOW);
    reply(&main, "m3", 1, NOW + 500);
    assert!(h.look(&mut c, NOW + 1_000));
    assert_eq!(output(&c, "s2"), 6);
    assert!(!c.settled());
    assert!(!h.look(&mut c, NOW + 2_000));
    h.whole(&mut c, NOW + 3_000);
    assert_eq!(output(&c, "s1"), 6);
    assert!(c.settled());
}

#[test]
fn hours_past_the_hourly_keep_are_folded_by_a_whole_pass_and_not_by_a_look_at_live_files() {
    let h = home("watch-fold");
    let main = h.transcript("p/s1.jsonl", "m1", 5, NOW);
    let mut c = collector();
    h.whole(&mut c, NOW);
    h.watch(&mut c, &[("s1", &main)], NOW);
    assert_eq!(c.history().sessions["s1"].hours.len(), 1);
    // Ten days on, the reply written is dated as the first was: an hour old enough to fold.
    let later = NOW + 10 * 86_400_000;
    reply(&main, "m2", 6, later);
    assert!(h.look(&mut c, later + 1_000));
    let held = &c.history().sessions["s1"];
    assert_eq!((held.hours.len(), held.days.len()), (1, 0));
    assert_eq!(output(&c, "s1"), 11);
    h.whole(&mut c, later + 2_000);
    let held = &c.history().sessions["s1"];
    assert_eq!((held.hours.len(), held.days.len()), (0, 1));
    assert_eq!(output(&c, "s1"), 11);
}
