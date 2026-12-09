//! Tests for the keeper's usage summary over a temporary home: no data, a first reading not
//! made, a history brought up to date, a busy lock, the setting in each form, a keeper
//! directory that is not ccworld's, and what the context says.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::rc::Rc;

use super::*;
use crate::hook::keeper::status;
use crate::testutil::TempDir;
use crate::tokens::ingest::tests::{append, big, line, text};
use crate::tokens::ingest::{Collector, Settings};

/// A minute after the fixtures' replies (2026-01-02T03:04:05Z).
const NOW: u64 = crate::tokens::ingest::tests::T0 + 60_000;

struct Home {
    tmp: TempDir,
    paths: Paths,
    uid: u32,
}

/// A `date` that says UTC.
fn utc() -> impl Fn(&[&str]) -> Option<String> {
    |_| Some("+0000".to_owned())
}

fn home(tag: &str) -> Home {
    let tmp = TempDir::new(tag);
    let env = BTreeMap::from([("HOME".to_owned(), tmp.path().to_string_lossy().into_owned())]);
    let paths = Paths::from_env(&env).unwrap();
    let uid = fs::metadata(tmp.path()).unwrap().uid();
    Home { tmp, paths, uid }
}

impl Home {
    /// The built-in keeper's directory, made as ccworld makes it.
    fn keeper(&self) -> PathBuf {
        let dir = builtin_profile(&self.paths).directory;
        ensure_private_dir(&dir, self.uid).unwrap();
        dir
    }

    fn transcript(&self, rel: &str, lines: &[String]) -> PathBuf {
        let path = self.paths.projects_dir().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text(lines)).unwrap();
        path
    }

    /// What the worker does on its first reading: reads everything and saves.
    fn first_reading(&self) {
        let settings = Settings {
            paths: &self.paths,
            uid: self.uid,
            lock_wait_ms: 0,
            save_every_ms: 0,
            backfill: true,
        };
        let mut c = Collector::new(History::default(), Ledger::default());
        c.run(&settings, &big(), NOW, &|_| Some(0), &|| NOW)
            .unwrap();
    }

    fn refresh(&self) -> Option<String> {
        let file = refresh(&self.paths, self.uid, NOW, &utc())?;
        Some(fs::read_to_string(file).unwrap())
    }

    fn history_file(&self) -> PathBuf {
        tokens_file::dir(&self.paths.state_dir).join("history.json")
    }
}

#[test]
fn with_no_transcripts_and_no_history_it_says_so_and_creates_nothing_else() {
    let h = home("usage-none");
    let dir = h.keeper();
    let said = h.refresh().unwrap();
    assert!(said.contains("No token usage has been recorded"), "{said}");
    assert!(
        said.contains("Main transcripts: 0 bytes in 0 files"),
        "{said}"
    );
    assert!(!h.paths.state_dir.exists());
    let mode = fs::metadata(dir.join("usage.md")).unwrap().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn before_the_first_reading_it_reads_nothing_and_says_the_totals_are_incomplete() {
    let h = home("usage-unfinished");
    h.keeper();
    h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let said = h.refresh().unwrap();
    assert!(
        said.contains("Incomplete: ccworld has not finished"),
        "{said}"
    );
    assert!(!said.contains("| s1 |"), "{said}");
    assert!(!h.history_file().exists(), "the hook must not backfill");
    // The sizes come from metadata, so they are there all the same.
    assert!(said.contains("bytes in 1 file. Subagent"), "{said}");
}

#[test]
fn once_the_first_reading_is_made_new_lines_are_read_and_saved() {
    let h = home("usage-current");
    h.keeper();
    let file = h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    h.first_reading();
    append(&file, &text(&[line("m2", 7)]));
    let said = h.refresh().unwrap();
    assert!(said.contains("Complete as of the time above."), "{said}");
    assert!(said.contains("| s1 | "), "{said}");
    assert!(said.contains("| alpha | 12 |"), "output 5 and 7: {said}");
    let saved = tokens_file::read_saved(&tokens_file::dir(&h.paths.state_dir)).unwrap();
    let sum: u64 = saved.sessions["s1"]
        .hours
        .values()
        .map(|t| t.counts.output)
        .sum();
    assert_eq!(sum, 12);
}

#[test]
fn a_busy_lock_gives_what_was_saved_and_says_it_may_be_behind() {
    let h = home("usage-busy");
    h.keeper();
    let file = h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    h.first_reading();
    append(&file, &text(&[line("m2", 7)]));
    let dir = tokens_file::dir(&h.paths.state_dir);
    let held = tokens_file::lock(&dir, h.uid, 0).unwrap().unwrap();
    let said = h.refresh().unwrap();
    drop(held);
    assert!(said.contains("up to a minute behind"), "{said}");
    assert!(
        said.contains("| alpha | 5 |"),
        "only what was saved: {said}"
    );
}

#[test]
fn a_busy_lock_before_any_save_says_the_reading_is_unfinished() {
    let h = home("usage-busy-none");
    h.keeper();
    h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let dir = tokens_file::dir(&h.paths.state_dir);
    let held = tokens_file::lock(&dir, h.uid, 0).unwrap().unwrap();
    let said = h.refresh().unwrap();
    drop(held);
    assert!(said.contains("Incomplete"), "{said}");
}

#[test]
fn the_cleanup_setting_is_reported_unset_set_and_damaged_and_never_changed() {
    let h = home("usage-setting");
    h.keeper();
    let said = h.refresh().unwrap();
    assert!(said.contains("cleanupPeriodDays is not set"), "{said}");
    let file = h.paths.settings_file();
    for (body, wanted) in [
        (r#"{"cleanupPeriodDays":14}"#, "cleanupPeriodDays is 14 in"),
        (
            "{oops",
            "could not be used for cleanupPeriodDays: it is not valid JSON",
        ),
    ] {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, body).unwrap();
        let said = h.refresh().unwrap();
        assert!(said.contains(wanted), "{said}");
        assert_eq!(fs::read_to_string(&file).unwrap(), body);
    }
}

#[test]
fn the_summary_holds_no_path_and_no_message_text() {
    let h = home("usage-private");
    h.keeper();
    let marker = "SECRET-MARKER-TEXT";
    let spoken = line("m1", 5).replace(
        r#""message":{"#,
        &format!(r#""message":{{"content":"{marker}","#),
    );
    assert!(spoken.contains(marker));
    h.transcript("p/s1.jsonl", &[spoken]);
    h.first_reading();
    let said = h.refresh().unwrap();
    assert!(said.contains("| s1 |"), "{said}");
    assert!(!said.contains(marker), "{said}");
    assert!(!said.contains("/work"), "{said}");
    assert!(!said.contains('/'), "{said}");
    assert!(!said.contains(h.tmp.path().to_str().unwrap()), "{said}");
}

#[test]
fn a_keeper_directory_that_is_not_the_built_in_one_gets_nothing() {
    let h = home("usage-custom");
    h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    // The built-in directory does not exist: the keeper runs somewhere else.
    assert_eq!(refresh(&h.paths, h.uid, NOW, &utc()), None);
    assert!(!builtin_profile(&h.paths).directory.exists());
    assert!(!h.paths.state_dir.exists(), "no work is done for nothing");
}

#[test]
fn a_keeper_directory_open_to_others_is_not_written_into() {
    let h = home("usage-open");
    let dir = h.keeper();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(refresh(&h.paths, h.uid, NOW, &utc()), None);
    assert!(!dir.join("usage.md").exists());
}

#[test]
fn the_context_names_the_file_when_it_was_written_and_not_otherwise() {
    let h = home("usage-context");
    let none = |_: &[u32], _: u64| Some(BTreeMap::new());
    let without = status(&h.paths, h.uid, Box::new(none), NOW, &utc());
    assert!(!without.contains("usage.md"), "{without}");
    let dir = h.keeper();
    let with = status(&h.paths, h.uid, Box::new(none), NOW, &utc());
    let named = format!("is the file {}", dir.join("usage.md").display());
    assert!(with.contains(&named), "{with}");
    assert!(with.contains(r#"{\"sessions\":[]"#), "{with}");
    assert!(dir.join("usage.md").exists());
}

#[test]
fn date_is_asked_once_for_an_instant_and_not_again_after_it_fails() {
    let calls = Rc::new(Cell::new(0));
    let seen = Rc::clone(&calls);
    let counting = move |_: &[&str]| {
        seen.set(seen.get() + 1);
        Some("+0200".to_owned())
    };
    let zone = Zone::new(&counting, 1000);
    assert_eq!(zone.try_at(5), Some(7200));
    assert_eq!(zone.try_at(5), Some(7200));
    assert_eq!(zone.at(5), 7200);
    assert_eq!(calls.get(), 1);

    let calls = Rc::new(Cell::new(0));
    let seen = Rc::clone(&calls);
    let failing = move |_: &[&str]| {
        seen.set(seen.get() + 1);
        None
    };
    let zone = Zone::new(&failing, 1000);
    assert_eq!(zone.try_at(1), None);
    let after_one = calls.get();
    assert_eq!(zone.try_at(2), None);
    assert_eq!(zone.try_at(3), None);
    assert_eq!(calls.get(), after_one);
    assert_eq!(zone.at(9), 0);
}

#[test]
fn the_summary_is_still_written_when_date_gives_nothing() {
    let h = home("usage-nodate");
    h.keeper();
    h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    h.first_reading();
    let nothing = |_: &[&str]| None;
    let file = refresh(&h.paths, h.uid, NOW, &nothing).unwrap();
    let said = fs::read_to_string(file).unwrap();
    assert!(said.contains("| s1 |"), "{said}");
}
