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

    fn prepare(&self, me: Process, now_ms: u64, running: &[Process]) -> Prepared {
        let starts = table(running);
        prepare(self.state(), Some(me), &self.keeper, now_ms, &starts)
    }
}

fn results(rules: &[Expiry]) -> Vec<Cleanup> {
    rules.iter().map(|e| *e.result.as_ref().unwrap()).collect()
}

#[test]
fn an_absent_record_is_written_and_an_older_approval_removed() {
    let world = World::new();
    world.approve(NOW - 1);
    let got = world.prepare(FIRST, NOW, &[FIRST]);
    let want = RunRecord {
        owner: FIRST,
        written_ms: NOW,
    };
    assert_eq!(got.record, Some(want));
    assert_eq!(
        world.record().unwrap(),
        "{\"pid\":11,\"start_s\":100,\"written_ms\":9000000}\n"
    );
    assert_eq!(results(&got.rules), [Cleanup::Removed]);
    assert!(got.rules[0].file.ends_with(format!("keeper/{RULE}")));
    assert!(!world.approved());
}

#[test]
fn a_record_of_a_dead_process_or_a_damaged_one_is_replaced() {
    for stale in [
        "{\"pid\":33,\"start_s\":300,\"written_ms\":1}",
        "{\"pid\":11,\"start_s\":100}",
        "{\"pid\":4294967297,\"start_s\":1,\"written_ms\":1}",
        "junk",
    ] {
        let world = World::new();
        world.dir.write(RECORD, stale);
        let got = world.prepare(SECOND, NOW, &[FIRST, SECOND]);
        let want = RunRecord {
            owner: SECOND,
            written_ms: NOW,
        };
        assert_eq!(got.record, Some(want), "{stale}");
    }
}

#[test]
fn a_live_record_is_left_and_only_older_approvals_are_removed() {
    let world = World::new();
    let first = world.prepare(FIRST, NOW, &[FIRST]).record;
    let written = world.record();

    world.approve(NOW + 1);
    let got = world.prepare(SECOND, NOW + 60_000, &[FIRST, SECOND]);
    assert_eq!(got.record, first);
    assert_eq!(world.record(), written);
    assert_eq!(results(&got.rules), [Cleanup::Newer]);
    assert!(world.approved());

    world.approve(NOW - 1);
    let got = world.prepare(SECOND, NOW + 60_000, &[FIRST, SECOND]);
    assert_eq!(results(&got.rules), [Cleanup::Removed]);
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
fn with_no_record_to_be_had_any_approval_is_removed() {
    let world = World::new();
    world.approve(NOW + 1);
    let got = prepare(world.state(), None, &world.keeper, NOW, &table(&[]));
    assert_eq!(got.record, None);
    assert_eq!(world.record(), None);
    assert_eq!(results(&got.rules), [Cleanup::Removed]);

    world.approve(NOW + 1);
    let missing = world.state().join("gone");
    let got = prepare(&missing, Some(FIRST), &world.keeper, NOW, &table(&[]));
    assert_eq!(got.record, None);
    assert_eq!(results(&got.rules), [Cleanup::Removed]);
}

#[test]
fn a_second_window_quitting_removes_nothing() {
    let world = World::new();
    world.prepare(FIRST, NOW, &[FIRST]);
    world.approve(NOW - 1);
    assert!(quit(world.state(), SECOND, &world.keeper).is_empty());
    // The owner's pid, started at another time, is another process.
    let reused = Process {
        start_s: 500,
        ..FIRST
    };
    assert!(quit(world.state(), reused, &world.keeper).is_empty());
    assert!(world.record().is_some());
    assert!(world.approved());
}

#[test]
fn the_owner_quitting_removes_the_record_and_even_a_newer_approval() {
    let world = World::new();
    world.prepare(FIRST, NOW, &[FIRST]);
    world.approve(NOW + 60_000);
    // `ps` gives whole seconds of age, so one start time can be read a second apart.
    let me = Process {
        start_s: FIRST.start_s + 1,
        ..FIRST
    };
    let got = quit(world.state(), me, &world.keeper);
    assert_eq!(results(&got), [Cleanup::Removed]);
    assert_eq!(world.record(), None);
    assert!(!world.approved());
}

#[test]
fn this_process_is_found_by_its_pid_at_the_time_in_seconds() {
    let asked = |pids: &[u32], now_s: u64| {
        assert_eq!(now_s, NOW / 1000);
        Some(BTreeMap::from([(pids[0], 100)]))
    };
    assert_eq!(this_process(11, NOW, &asked), Some(FIRST));
    assert_eq!(this_process(11, NOW, &table(&[])), None);
    assert_eq!(this_process(11, NOW, &|_, _| None), None);
}
