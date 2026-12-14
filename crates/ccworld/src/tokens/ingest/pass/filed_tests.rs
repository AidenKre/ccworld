//! A collector with its reply ids in a file against one with them in memory, over the same
//! transcripts: the same totals and the same history file, byte for byte. And a collector
//! whose ids cannot be read shows and saves nothing until it has loaded again.

use std::fs;
use std::io;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use super::tests::{Home, LATE, fresh, home};
use super::*;
use crate::claude::tokens_file::ids_file;
use crate::sys::read_capped;
use crate::tokens::fake::{self, Faults};
use crate::tokens::ingest::tests::{big, line, sum};
use crate::tokens::ingest::{Collector, scan};

/// A pass over every transcript there is now.
fn pass(c: &mut Collector, settings: &Settings, budget: &Budget) -> io::Result<Pass> {
    let files = scan(&settings.paths.projects_dir());
    c.run_listed(&files, settings, budget, LATE, &|_| Some(0), &|| 0)
}

fn outside(make: NewScratch) -> Collector {
    let mut c = fresh();
    c.ids_outside(make);
    c
}

fn history_file(paths: &Paths) -> PathBuf {
    tokens_file::dir(&paths.state_dir).join("history.json")
}

fn saved(paths: &Paths) -> String {
    read_capped(&history_file(paths), 1 << 20).unwrap().unwrap()
}

fn output(c: &Collector) -> u64 {
    let sessions = c.history().sessions.keys();
    sessions.map(|id| sum(c, id).counts.output).sum()
}

/// One set of transcripts read by two collectors, each with a state directory of its own.
struct Both {
    home: Home,
    filed_paths: Paths,
    held: Collector,
    filed: Collector,
}

impl Both {
    fn new(tag: &str) -> Both {
        let home = home(tag);
        let mut filed_paths = home.paths.clone();
        filed_paths.state_dir.set_file_name("filed");
        Both {
            home,
            filed_paths,
            held: fresh(),
            filed: outside(ids_file),
        }
    }

    fn paths(&self) -> [&Paths; 2] {
        [&self.home.paths, &self.filed_paths]
    }

    /// A pass of each, which must agree with the other and count `total` in all.
    fn agree(&mut self, total: u64, step: &str) {
        let settings = self.home.settings(0);
        pass(&mut self.held, &settings, &big()).unwrap();
        let settings = Settings {
            paths: &self.filed_paths,
            ..settings
        };
        pass(&mut self.filed, &settings, &big()).unwrap();
        self.same(step);
        assert_eq!(output(&self.filed), total, "{step}");
        assert!(self.filed.ledger().is_filed(), "{step}");
        assert!(!self.held.ledger().is_filed(), "{step}");
    }

    fn same(&self, step: &str) {
        assert_eq!(self.filed.history(), self.held.history(), "{step}");
        assert_eq!(self.filed.shown(), Some(self.held.history()), "{step}");
        assert_eq!(saved(&self.filed_paths), saved(&self.home.paths), "{step}");
    }
}

fn lines(ids: &[(&str, u64)]) -> Vec<String> {
    ids.iter().map(|&(id, output)| line(id, output)).collect()
}

#[test]
fn filed_ids_give_the_same_totals_and_the_same_file_as_held_ones() {
    let mut both = Both::new("filed-same");
    let first = lines(&[("m1", 1), ("m2", 2), ("m3", 4)]);
    let s1 = both.home.transcript("p/s1.jsonl", &first);
    both.agree(7, "one session");

    // Resumed: the earlier replies are copied, one more follows.
    let mut resumed = first.clone();
    resumed.push(line("m4", 8));
    both.home.transcript("p/s2.jsonl", &resumed);
    both.agree(15, "resumed");

    // A subagent's file repeats one of them and adds one.
    let fork = lines(&[("m2", 2), ("m5", 16)]);
    both.home.transcript("p/s2/subagents/agent-a.jsonl", &fork);
    both.agree(31, "forked");

    fs::remove_file(&s1).unwrap();
    both.agree(31, "deleted");
    // Its replies are still held by the copy.
    both.home.transcript("p/s3.jsonl", &first);
    both.agree(31, "copied again");

    both.held = fresh();
    both.filed = outside(ids_file);
    let again = lines(&[("m1", 1), ("m5", 16), ("m6", 32)]);
    both.home.transcript("p/s4.jsonl", &again);
    both.agree(63, "started again");

    // Another writer saves, and each reloads what it saved.
    let more = lines(&[("m6", 32), ("m7", 64)]);
    both.home.transcript("p/s5.jsonl", &more);
    for paths in both.paths() {
        let settings = Settings {
            paths,
            ..both.home.settings(0)
        };
        pass(&mut fresh(), &settings, &big()).unwrap();
    }
    let last = lines(&[("m3", 4), ("m7", 64), ("m8", 128)]);
    both.home.transcript("p/s6.jsonl", &last);
    both.agree(255, "reloaded");

    // Gone for good, then seen as new: nothing holds these any more.
    for name in ["s2", "s3", "s4", "s5", "s6"] {
        fs::remove_file(s1.with_file_name(format!("{name}.jsonl"))).unwrap();
    }
    both.agree(255, "all but the subagent gone");
    both.home.transcript("p/s7.jsonl", &first);
    both.agree(255 + 5, "m1 and m3 are new, m2 is the subagent's");
}

#[test]
fn a_first_reading_keeps_its_ids_in_memory_until_it_ends() {
    let h = home("filed-backfill");
    h.transcript("p/s1.jsonl", &lines(&[("m1", 1)]));
    h.transcript("p/s2.jsonl", &lines(&[("m1", 1), ("m2", 2)]));
    let tiny = Budget {
        bytes: 1,
        until_ms: u64::MAX,
    };
    let mut c = outside(ids_file);
    pass(&mut c, &h.settings(0), &tiny).unwrap();
    assert!(!c.history().backfill_done);
    assert!(!c.ledger().is_filed());
    pass(&mut c, &h.settings(0), &tiny).unwrap();
    assert!(c.history().backfill_done);
    assert!(c.ledger().is_filed());
    assert_eq!(output(&c), 3);
}

/// A collector with a fake scratch that has read `s1` and saved.
fn read_once(tag: &str, save_every_ms: u64) -> (Home, Collector) {
    fake::fail(Faults::default());
    let h = home(tag);
    h.transcript("p/s1.jsonl", &lines(&[("m1", 1), ("m2", 2)]));
    let mut c = outside(fake::new_scratch);
    pass(&mut c, &h.settings(save_every_ms), &big()).unwrap();
    assert!(c.ledger().is_filed());
    (h, c)
}

const UNREADABLE: Faults = Faults {
    read: true,
    write: false,
    another: false,
};

/// What `s2`, a resumed copy of `s1` with one reply more, comes to once `c` can read again:
/// each reply once, in what is shown and in the file.
fn counts_each_once(h: &Home, c: &mut Collector) {
    fake::fail(Faults::default());
    pass(c, &h.settings(0), &big()).unwrap();
    assert_eq!(c.shown().map(|_| output(c)), Some(7));
    let mut held = fresh();
    let mut paths = h.paths.clone();
    paths.state_dir.set_file_name("held");
    let settings = Settings {
        paths: &paths,
        ..h.settings(0)
    };
    pass(&mut held, &settings, &big()).unwrap();
    assert_eq!(c.history(), held.history());
    assert_eq!(saved(&h.paths), saved(&paths));
}

fn resume(h: &Home) {
    let copy = lines(&[("m1", 1), ("m2", 2), ("m3", 4)]);
    h.transcript("p/s2.jsonl", &copy);
}

#[test]
fn a_read_that_fails_in_a_pass_shows_and_saves_nothing() {
    let (h, mut c) = read_once("filed-pass-fails", 0);
    let before = saved(&h.paths);
    resume(&h);
    fake::fail(UNREADABLE);
    assert!(pass(&mut c, &h.settings(0), &big()).is_err());
    assert_eq!(c.shown(), None);
    c.flush(&h.settings(0), LATE).unwrap();
    assert_eq!(saved(&h.paths), before);
    counts_each_once(&h, &mut c);
}

#[test]
fn a_read_that_fails_while_saving_leaves_the_file_as_it_was() {
    let (h, mut c) = read_once("filed-save-fails", u64::MAX);
    let before = saved(&h.paths);
    resume(&h);
    // Read, and held back by the spacing.
    pass(&mut c, &h.settings(u64::MAX), &big()).unwrap();
    assert_eq!(c.shown().map(|_| output(&c)), Some(7));
    fake::fail(UNREADABLE);
    assert!(c.flush(&h.settings(0), LATE).is_err());
    assert_eq!(c.shown(), None);
    assert_eq!(saved(&h.paths), before);
    c.flush(&h.settings(0), LATE).unwrap();
    assert_eq!(saved(&h.paths), before);
    counts_each_once(&h, &mut c);
}

#[test]
fn nothing_is_shown_until_a_load_succeeds_again() {
    let (h, mut c) = read_once("filed-load-fails", 0);
    let file = history_file(&h.paths);
    let kept = file.with_file_name("kept");
    resume(&h);
    fake::fail(UNREADABLE);
    assert!(pass(&mut c, &h.settings(0), &big()).is_err());
    fake::fail(Faults::default());
    // A link to itself cannot be read.
    fs::rename(&file, &kept).unwrap();
    symlink("history.json", &file).unwrap();
    assert!(pass(&mut c, &h.settings(0), &big()).is_err());
    assert_eq!(c.shown(), None);
    fs::rename(&kept, &file).unwrap();
    counts_each_once(&h, &mut c);
}

fn no_room(_: &Path) -> io::Result<Box<dyn Scratch>> {
    Err(io::ErrorKind::StorageFull.into())
}

#[test]
fn ids_stay_in_memory_where_there_is_no_room_for_them() {
    let h = home("filed-no-room");
    h.transcript("p/s1.jsonl", &lines(&[("m1", 1), ("m2", 2)]));
    let mut c = outside(no_room);
    pass(&mut c, &h.settings(0), &big()).unwrap();
    assert!(!c.ledger().is_filed());
    resume(&h);
    counts_each_once(&h, &mut c);
}

#[test]
fn ids_stay_in_memory_where_they_cannot_be_written() {
    fake::fail(Faults {
        write: true,
        ..Faults::default()
    });
    let h = home("filed-no-write");
    h.transcript("p/s1.jsonl", &lines(&[("m1", 1), ("m2", 2)]));
    let mut c = outside(fake::new_scratch);
    pass(&mut c, &h.settings(0), &big()).unwrap();
    assert!(!c.ledger().is_filed());
    assert_eq!(c.shown().map(|_| output(&c)), Some(3));
    resume(&h);
    counts_each_once(&h, &mut c);
}
