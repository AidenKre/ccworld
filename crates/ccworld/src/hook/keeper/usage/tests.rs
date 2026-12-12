//! Tests for the keeper's usage summary over a temporary home: no data, a first reading not
//! made, a history brought up to date, a busy lock, the setting in each form, a keeper
//! directory that is not ccworld's, a summary too young to write again, a reading cut short and
//! what the context says.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::rc::Rc;
use std::time::{Duration, SystemTime};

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

/// Makes `file` look written `age_ms` before [`NOW`]; a negative age is the future.
fn written(file: &Path, age_ms: i64) {
    let at = NOW.checked_add_signed(-age_ms).unwrap();
    let handle = fs::File::options().write(true).open(file).unwrap();
    handle
        .set_modified(UNIX_EPOCH + Duration::from_millis(at))
        .unwrap();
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

    /// Where a keeper started the built-in way runs, made or not.
    fn builtin(&self) -> PathBuf {
        builtin_profile(&self.paths).directory
    }

    fn refresh(&self) -> Option<String> {
        let file = refresh(&self.paths, self.uid, &self.builtin(), None, NOW, &utc())?;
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
    assert_eq!(
        refresh(&h.paths, h.uid, &h.builtin(), None, NOW, &utc()),
        None
    );
    assert!(!builtin_profile(&h.paths).directory.exists());
    assert!(!h.paths.state_dir.exists(), "no work is done for nothing");
}

#[test]
fn a_keeper_run_in_another_directory_gets_nothing_though_the_built_in_one_exists() {
    let h = home("usage-elsewhere");
    let builtin = h.keeper();
    h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let own = h.tmp.path().join("mine");
    ensure_private_dir(&own, h.uid).unwrap();
    assert_eq!(refresh(&h.paths, h.uid, &own, None, NOW, &utc()), None);
    assert!(!builtin.join("usage.md").exists());
    assert!(!own.join("usage.md").exists());
    assert!(!h.paths.state_dir.exists(), "no work is done for nothing");
    let none = |_: &[u32], _: u64| Some(BTreeMap::new());
    for directory in [Some(own.as_path()), None] {
        let said = status(
            &mut io::empty(),
            &h.paths,
            h.uid,
            directory,
            Box::new(none),
            NOW,
            &utc(),
        );
        assert!(!said.contains("usage.md"), "{said}");
    }
    assert!(!builtin.join("usage.md").exists());
}

#[test]
fn a_summary_written_a_moment_ago_is_kept_and_an_older_one_is_written_again() {
    let h = home("usage-throttle");
    let dir = h.keeper();
    let file = dir.join("usage.md");
    let transcript = h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    h.first_reading();
    assert!(h.refresh().unwrap().contains("| alpha | 5 |"));
    append(&transcript, &text(&[line("m2", 7)]));
    written(&file, i64::try_from(FRESH_MS).unwrap() - 1);
    let kept = h.refresh().unwrap();
    assert!(
        kept.contains("| alpha | 5 |"),
        "too young to write again: {kept}"
    );
    assert!(!kept.contains("| alpha | 12 |"), "{kept}");
    for age in [i64::try_from(FRESH_MS).unwrap(), -1000] {
        written(&file, age);
        let said = h.refresh().unwrap();
        assert!(said.contains("| alpha | 12 |"), "age {age}: {said}");
    }
}

#[test]
fn a_reading_cut_short_by_its_budget_says_the_totals_may_be_behind() {
    let h = home("usage-behind");
    let dir = h.keeper();
    let first = h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let second = h.transcript("p/s2.jsonl", &[line("m2", 7)]);
    h.first_reading();
    append(&first, &text(&[line("m3", 1)]));
    append(&second, &text(&[line("m4", 2)]));
    let budget = Budget {
        bytes: 1,
        until_ms: NOW + READ_MS,
    };
    let file = refresh_within(&h.paths, h.uid, &dir, None, NOW, &utc(), &budget).unwrap();
    let said = fs::read_to_string(file).unwrap();
    assert!(said.contains("up to a minute behind"), "{said}");
    assert!(!said.contains("Incomplete"), "{said}");
    // One of the two files was read to its new end, not both: 5 + 1 and 7, not 2 more.
    assert!(said.contains("Total: 2 sessions, output 13,"), "{said}");
}

/// The real time, in milliseconds: what a file made by a test is young against.
fn real_now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    u64::try_from(since.as_millis()).unwrap()
}

#[test]
fn a_young_link_where_the_summary_goes_is_replaced_and_not_followed() {
    let h = home("usage-link");
    let dir = h.keeper();
    let elsewhere = h.tmp.path().join("elsewhere.txt");
    fs::write(&elsewhere, "not for ccworld").unwrap();
    std::os::unix::fs::symlink(&elsewhere, dir.join("usage.md")).unwrap();
    // The link and its target were made a moment ago, so only the kind of file keeps the
    // summary from being taken for a fresh one.
    let file = refresh(&h.paths, h.uid, &dir, None, real_now(), &utc()).unwrap();
    let said = fs::read_to_string(file).unwrap();
    assert!(said.contains("No token usage has been recorded"), "{said}");
    assert_eq!(fs::read_to_string(&elsewhere).unwrap(), "not for ccworld");
    let meta = fs::symlink_metadata(dir.join("usage.md")).unwrap();
    assert!(meta.is_file(), "a file of its own now, not a link");
}

#[test]
fn a_young_directory_where_the_summary_goes_is_not_taken_for_one() {
    let h = home("usage-dir");
    let dir = h.keeper();
    fs::create_dir(dir.join("usage.md")).unwrap();
    assert_eq!(
        refresh(&h.paths, h.uid, &dir, None, real_now(), &utc()),
        None
    );
    assert!(dir.join("usage.md").is_dir());
}

#[test]
fn a_keeper_directory_open_to_others_is_not_written_into() {
    let h = home("usage-open");
    let dir = h.keeper();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        refresh(&h.paths, h.uid, &h.builtin(), None, NOW, &utc()),
        None
    );
    assert!(!dir.join("usage.md").exists());
}

#[test]
fn the_context_names_the_file_when_it_was_written_and_not_otherwise() {
    let h = home("usage-context");
    let none = |_: &[u32], _: u64| Some(BTreeMap::new());
    let without = status(
        &mut io::empty(),
        &h.paths,
        h.uid,
        Some(&h.builtin()),
        Box::new(none),
        NOW,
        &utc(),
    );
    assert!(!without.contains("usage.md"), "{without}");
    let dir = h.keeper();
    let with = status(
        &mut io::empty(),
        &h.paths,
        h.uid,
        Some(&h.builtin()),
        Box::new(none),
        NOW,
        &utc(),
    );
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
    let file = refresh(&h.paths, h.uid, &h.builtin(), None, NOW, &nothing).unwrap();
    let said = fs::read_to_string(file).unwrap();
    assert!(said.contains("| s1 |"), "{said}");
}

#[test]
fn the_keepers_own_prompt_saves_its_session_as_the_keeper() {
    let h = home("usage-keeper-mark");
    h.keeper();
    h.transcript("p/k.jsonl", &[line("m1", 5)]);
    h.transcript("p/s1.jsonl", &[line("m2", 6)]);
    h.first_reading();
    let none = |_: &[u32], _: u64| Some(BTreeMap::new());
    let payload = r#"{"hook_event_name":"UserPromptSubmit","session_id":"k","prompt":"hi"}"#;
    let said = status(
        &mut payload.as_bytes(),
        &h.paths,
        h.uid,
        Some(&h.builtin()),
        Box::new(none),
        NOW,
        &utc(),
    );
    assert!(said.contains("usage.md"), "{said}");
    // No ccworld is running: what the next one loads has the mark.
    let saved = tokens_file::read_saved(&tokens_file::dir(&h.paths.state_dir)).unwrap();
    assert!(saved.sessions["k"].label.keeper);
    assert!(!saved.sessions["s1"].label.keeper);
    assert_eq!(saved.sessions["k"].label.name, "");
}

#[test]
fn a_refresh_marks_the_keeper_it_is_given_and_no_other() {
    let h = home("usage-keeper-given");
    let dir = h.keeper();
    h.transcript("p/k.jsonl", &[line("m1", 5)]);
    h.first_reading();
    let history = || tokens_file::read_saved(&tokens_file::dir(&h.paths.state_dir)).unwrap();
    refresh(&h.paths, h.uid, &dir, None, NOW, &utc()).unwrap();
    assert!(!history().sessions["k"].label.keeper);
    fs::remove_file(dir.join("usage.md")).unwrap();
    refresh(&h.paths, h.uid, &dir, Some("k"), NOW, &utc()).unwrap();
    assert!(history().sessions["k"].label.keeper);
}

#[test]
fn the_time_written_follows_ccworlds_clock_setting() {
    let h = home("usage-clock");
    h.keeper();
    let file = h.paths.prefs_file();
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    // NOW is 03:05 UTC on a Friday.
    let said = h.refresh().unwrap();
    assert!(said.contains("Written Fri 03:05 local time."), "{said}");
    for (body, wanted) in [
        (r#"{"clock":"12h"}"#, "Written Fri 3:05 AM local time."),
        (r#"{"clock":"24h"}"#, "Written Fri 03:05 local time."),
        (r#"{"clock":"noon"}"#, "Written Fri 03:05 local time."),
    ] {
        fs::write(&file, body).unwrap();
        fs::remove_file(h.keeper().join(summary::FILE)).unwrap();
        let said = h.refresh().unwrap();
        assert!(said.contains(wanted), "{body}: {said}");
    }
}
