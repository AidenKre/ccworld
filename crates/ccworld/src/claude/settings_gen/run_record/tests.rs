//! Tests for the run record: who writes it, when it counts, and what each exit removes. The
//! process table is a map the test builds.

use super::*;
use crate::testutil::TempDir;
use std::fs::File;
use std::time::{Duration, UNIX_EPOCH};

const RULE: &str = ".claude/settings.local.json";
const ALLOWED: &str = r#"{"permissions":{"allow":["SendMessage"]}}"#;
const NOW: u64 = 9_000_000;

const FIRST: Process = Process {
    pid: 11,
    start_s: 100,
};
const SECOND: Process = Process {
    pid: 22,
    start_s: 200,
};

/// A process table holding `running`.
fn table(running: &[Process]) -> impl Fn(&[u32], u64) -> Option<BTreeMap<u32, u64>> + use<> {
    let all: BTreeMap<u32, u64> = running.iter().map(|p| (p.pid, p.start_s)).collect();
    move |pids, _| {
        Some(
            pids.iter()
                .filter_map(|pid| Some((*pid, *all.get(pid)?)))
                .collect(),
        )
    }
}

/// A state directory and a keeper directory, which is a repository of its own so that no
/// repository around the temporary directory is ever looked into.
struct World {
    dir: TempDir,
    keeper: [PathBuf; 1],
}

impl World {
    fn new() -> World {
        let dir = TempDir::new("run");
        let keeper = dir.path().join("keeper");
        fs::create_dir_all(keeper.join(".git")).unwrap();
        World {
            keeper: [keeper],
            dir,
        }
    }

    fn state(&self) -> &Path {
        self.dir.path()
    }

    fn record(&self) -> Option<String> {
        read_capped(&self.state().join(RECORD), MAX_RECORD).unwrap()
    }

    /// Saves the approval as a file last modified at `ms`.
    fn approve(&self, ms: u64) {
        let path = self.dir.write(&format!("keeper/{RULE}"), ALLOWED);
        let file = File::options().write(true).open(path).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_millis(ms))
            .unwrap();
    }

    fn approved(&self) -> bool {
        let path = self.keeper[0].join(RULE);
        let text = read_capped(&path, MAX_RECORD).unwrap().unwrap();
        text.contains("SendMessage")
    }

    fn rule(&self) -> PathBuf {
        rule_file(&self.keeper[0])
    }

    fn prepare(&self, me: Process, now_ms: u64, running: &[Process]) -> Prepared {
        let starts = table(running);
        prepare(self.state(), me.pid, &self.keeper, now_ms, &starts)
    }

    fn honoured(&self, running: &[Process]) -> bool {
        approval_saved(self.state(), &self.keeper[0], NOW, &table(running))
    }
}

fn results(rules: &[Expiry]) -> Vec<Cleanup> {
    rules.iter().map(|e| *e.result.as_ref().unwrap()).collect()
}

fn record_of(owner: Process, written_ms: u64, cleared: &[PathBuf]) -> RunRecord {
    RunRecord {
        owner,
        written_ms,
        cleared: cleared.to_vec(),
    }
}

#[test]
fn an_absent_record_is_written_and_the_approval_removed() {
    let world = World::new();
    world.approve(NOW - 1);
    let got = world.prepare(FIRST, NOW, &[FIRST]);
    assert_eq!(got.record, Some(record_of(FIRST, NOW, &[world.rule()])));
    assert_eq!(
        world.record().unwrap(),
        format!(
            "{{\"pid\":11,\"start_s\":100,\"written_ms\":9000000,\"cleared\":[\"{}\"]}}\n",
            world.rule().display()
        )
    );
    assert_eq!(results(&got.rules), [Cleanup::Removed]);
    assert_eq!(got.rules[0].file, world.rule());
    assert!(!world.approved());
}

#[test]
fn a_file_with_no_approval_or_no_file_counts_as_cleared() {
    for (text, want) in [(None, Cleanup::Absent), (Some("{}"), Cleanup::Unchanged)] {
        let world = World::new();
        if let Some(text) = text {
            world.dir.write(&format!("keeper/{RULE}"), text);
        }
        let got = world.prepare(FIRST, NOW, &[FIRST]);
        assert_eq!(results(&got.rules), [want]);
        assert_eq!(got.record.unwrap().cleared, [world.rule()]);
    }
}

#[test]
fn a_record_of_a_dead_process_or_a_damaged_one_is_replaced() {
    for stale in [
        "{\"pid\":33,\"start_s\":300,\"written_ms\":1,\"cleared\":[\"RULE\"]}",
        "{\"pid\":11,\"start_s\":100}",
        "{\"pid\":4294967297,\"start_s\":1,\"written_ms\":1}",
        "junk",
    ] {
        let world = World::new();
        let rule = world.rule();
        world
            .dir
            .write(RECORD, &stale.replace("RULE", rule.to_str().unwrap()));
        world.approve(NOW + 1);
        let got = world.prepare(SECOND, NOW, &[FIRST, SECOND]);
        assert_eq!(got.record, Some(record_of(SECOND, NOW, &[rule])), "{stale}");
        assert_eq!(results(&got.rules), [Cleanup::Removed], "{stale}");
    }
}

#[test]
fn a_cleared_file_is_left_alone_by_every_window_of_the_run() {
    let world = World::new();
    let first = world.prepare(FIRST, NOW, &[FIRST]).record;
    let written = world.record();
    world.approve(NOW + 1);
    let got = world.prepare(SECOND, NOW + 60_000, &[FIRST, SECOND]);
    assert_eq!(got.record, first);
    assert_eq!(world.record(), written);
    assert_eq!(results(&got.rules), [Cleanup::Kept]);
    assert!(world.approved());
}

#[test]
fn a_file_this_run_has_not_cleared_loses_even_a_newer_approval() {
    let world = World::new();
    prepare(world.state(), FIRST.pid, &[], NOW, &table(&[FIRST]));
    world.approve(NOW + 1);
    let got = world.prepare(SECOND, NOW + 60_000, &[FIRST, SECOND]);
    assert_eq!(results(&got.rules), [Cleanup::Removed]);
    assert!(!world.approved());
    // Added to the record of the first window, whose owner and time stay.
    assert_eq!(got.record, Some(record_of(FIRST, NOW, &[world.rule()])));
    assert_eq!(read_record(world.state()), got.record);
}

#[test]
fn a_failed_cleanup_is_not_recorded_and_is_tried_again() {
    let world = World::new();
    world.dir.write(&format!("keeper/{RULE}"), "not json");
    let got = world.prepare(FIRST, NOW, &[FIRST]);
    assert!(got.rules[0].result.is_err());
    assert_eq!(got.record, Some(record_of(FIRST, NOW, &[])));
    assert!(!world.honoured(&[FIRST]));

    // A newer file now, which still holds the approval of before this run.
    world.approve(NOW + 1);
    assert!(!world.honoured(&[FIRST]));
    let got = world.prepare(FIRST, NOW + 2, &[FIRST]);
    assert_eq!(results(&got.rules), [Cleanup::Removed]);
    assert_eq!(got.record.unwrap().cleared, [world.rule()]);
}

#[test]
fn an_approval_is_honoured_only_when_everything_holds() {
    let world = World::new();
    assert!(!world.honoured(&[FIRST]), "no record");
    world.prepare(FIRST, NOW, &[FIRST]);
    assert!(!world.honoured(&[FIRST]), "no file");

    world.approve(NOW + 1);
    assert!(world.honoured(&[FIRST]));
    assert!(!world.honoured(&[]), "owner gone");
    world.approve(NOW);
    assert!(!world.honoured(&[FIRST]), "not modified after the record");

    for text in [
        "{\"permissions\":{\"ask\":[\"SendMessage\"]}}",
        "not json",
        "{\"permissions\":{\"allow\":[\"SendMessage\"]},\"permissions\":{}}",
    ] {
        world.dir.write(&format!("keeper/{RULE}"), text);
        assert!(!world.honoured(&[FIRST]), "{text}");
    }
}

#[test]
fn an_approval_in_a_file_the_record_has_not_cleared_is_not_honoured() {
    let world = World::new();
    prepare(world.state(), FIRST.pid, &[], NOW, &table(&[FIRST]));
    world.approve(NOW + 1);
    assert!(!world.honoured(&[FIRST]));
}

#[test]
fn a_reused_pid_with_another_start_time_is_not_live() {
    let world = World::new();
    world.prepare(FIRST, NOW, &[FIRST]);
    let started_at = |start_s| table(&[Process { start_s, ..FIRST }]);
    assert!(live_record(world.state(), NOW, &started_at(FIRST.start_s)).is_some());
    let later = FIRST.start_s + crate::procs::START_SLACK_S + 1;
    assert_eq!(live_record(world.state(), NOW, &started_at(later)), None);
    assert_eq!(live_record(world.state(), NOW, &|_, _| None), None);
    assert_eq!(live_record(world.state(), NOW, &table(&[])), None);
    let asked_in_seconds = |pids: &[u32], now_s: u64| {
        assert_eq!(now_s, NOW / 1000);
        started_at(FIRST.start_s)(pids, now_s)
    };
    assert!(live_record(world.state(), NOW, &asked_in_seconds).is_some());
}

#[test]
fn prepare_asks_once_about_itself_and_the_owner_in_seconds() {
    let world = World::new();
    world.prepare(FIRST, NOW, &[FIRST]);
    let asked = std::cell::RefCell::new(Vec::new());
    let probe = |pids: &[u32], now_s: u64| {
        asked.borrow_mut().push((pids.to_vec(), now_s));
        table(&[FIRST, SECOND])(pids, now_s)
    };
    prepare(world.state(), SECOND.pid, &world.keeper, NOW, &probe);
    assert_eq!(*asked.borrow(), [(vec![22, 11], NOW / 1000)]);
}

#[test]
fn a_probe_that_cannot_tell_leaves_the_record_alone() {
    let world = World::new();
    world.prepare(FIRST, NOW, &[FIRST]);
    let written = world.record();
    let failed: Starts = &|_, _| None;
    // Knows the owner but not the caller: not an answer to trust.
    let partial = table(&[FIRST]);
    for probe in [failed, &partial] {
        world.approve(NOW + 1);
        let got = prepare(world.state(), SECOND.pid, &world.keeper, NOW, probe);
        assert_eq!(got.record, None);
        assert_eq!(world.record(), written);
        // The record had cleared the file, so the approval is left for it to judge.
        assert_eq!(results(&got.rules), [Cleanup::Kept]);
    }
}

#[test]
fn with_no_record_to_be_had_any_approval_is_removed() {
    let world = World::new();
    world.approve(NOW + 1);
    let got = prepare(world.state(), FIRST.pid, &world.keeper, NOW, &|_, _| None);
    assert_eq!(got.record, None);
    assert_eq!(world.record(), None);
    assert_eq!(results(&got.rules), [Cleanup::Removed]);

    world.approve(NOW + 1);
    let missing = world.state().join("gone");
    let got = prepare(&missing, FIRST.pid, &world.keeper, NOW, &table(&[FIRST]));
    assert_eq!(got.record, None);
    assert_eq!(results(&got.rules), [Cleanup::Removed]);
}

#[test]
fn a_second_window_quitting_removes_nothing() {
    let world = World::new();
    world.prepare(FIRST, NOW, &[FIRST]);
    world.approve(NOW + 1);
    assert!(quit(world.state(), SECOND.pid, &[]).is_empty());
    assert!(world.record().is_some());
    assert!(world.approved());
}

#[test]
fn the_owner_quitting_removes_the_record_and_the_approval_from_every_cleared_file() {
    let world = World::new();
    world.prepare(FIRST, NOW, &[FIRST]);
    world.approve(NOW + 60_000);
    let got = quit(world.state(), FIRST.pid, &[]);
    assert_eq!(results(&got), [Cleanup::Removed]);
    assert_eq!(got[0].file, world.rule());
    assert_eq!(world.record(), None);
    assert!(!world.approved());
}

#[test]
fn a_quit_leaves_a_spared_rule_file_alone() {
    let world = World::new();
    world.prepare(FIRST, NOW, &[FIRST]);
    world.approve(NOW + 60_000);
    let got = quit(world.state(), FIRST.pid, &[world.rule()]);
    assert!(got.is_empty(), "the file is not opened");
    assert_eq!(world.record(), None, "the record still goes");
    assert!(world.approved(), "the approval is left where it was");
}

#[test]
fn a_spared_rule_file_is_spared_under_another_spelling_of_its_path() {
    let world = World::new();
    // The same file through a link and through a `..`, as an owner may spell the directory.
    let link = world.dir.path().join("link");
    std::os::unix::fs::symlink(&world.keeper[0], &link).unwrap();
    let dotted = world.dir.path().join("keeper/../keeper");
    for spare in [rule_file(&link), rule_file(&dotted)] {
        world.prepare(FIRST, NOW, &[FIRST]);
        world.approve(NOW + 60_000);
        let got = quit(world.state(), FIRST.pid, std::slice::from_ref(&spare));
        assert!(got.is_empty(), "{}", spare.display());
        assert!(world.approved(), "{}", spare.display());
    }
    // Another file is not spared by being named.
    world.prepare(FIRST, NOW, &[FIRST]);
    let other = world.dir.path().join("other/settings.local.json");
    assert_eq!(quit(world.state(), FIRST.pid, &[other]).len(), 1);
    assert!(!world.approved());
}
