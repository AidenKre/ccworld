//! Tests for starting and stopping the profiler: off means nothing is made, a running profiler
//! writes samples on its own thread and a final summary when dropped, and old runs are pruned.

use super::*;
use crate::testutil::TempDir;
use ccworld_json::{Value, parse};
use ccworld_term::PresentStats;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicU64, Ordering};

mod ending;

const STAT: &str = "42 (ccworld) S 1 42 42 0 -1 0 0 0 0 0 150 50 0 0 20 0 3 0 777 1000 50 0 1 1 0 \
                    0 0 0 0 0 0 0 0 0 17 2 0 0 0 0 0\n";

/// A `/proc`-shaped tree holding this fake process.
fn proc_tree(dir: &TempDir) -> Reader {
    dir.write("proc/self/stat", STAT);
    dir.write("proc/self/status", "VmRSS:\t 2000 kB\n");
    Reader::proc(&dir.path().join("proc"))
}

fn settings(dir: &TempDir) -> Settings {
    let runs = dir.path().join("profile");
    fs::create_dir(&runs).unwrap();
    let mut settings = Settings::new(runs, 1_700_000_000, proc_tree(dir));
    settings.interval = Duration::from_millis(15);
    settings
}

fn lines(path: &Path) -> Vec<Value> {
    let text = fs::read_to_string(path).unwrap();
    text.lines().map(|l| parse(l).unwrap()).collect()
}

fn kind(line: &Value) -> &str {
    line.get("kind").and_then(Value::as_str).unwrap()
}

/// Whether the file holds a complete sample line. Only a line ending in a newline counts, because
/// the sampler appends each line in one write and a read can land partway through it.
fn a_whole_sample_is_in(path: &Path) -> bool {
    fs::read_to_string(path)
        .unwrap()
        .split_inclusive('\n')
        .any(|line| line.ends_with('\n') && kind(&parse(line).unwrap()) == "sample")
}

#[test]
fn the_profiler_is_asked_for_by_the_flag_or_by_the_variable_being_one() {
    assert!(!wanted(false, None));
    assert!(wanted(true, None));
    assert!(wanted(false, Some("1")));
    assert!(wanted(false, Some(" 1\n")));
    assert!(wanted(true, Some("0")));
    for other in ["0", "", "true", "yes", "11", "debug"] {
        assert!(!wanted(false, Some(other)), "{other:?}");
    }
}

#[test]
fn off_makes_no_file_no_directory_and_no_thread() {
    let dir = TempDir::new("profile-off");
    let runs = dir.path().join("state/profile");
    assert!(start(None).unwrap().is_none());
    assert!(!runs.exists());
    assert!(!dir.path().join("state").exists());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn a_running_profiler_samples_on_its_own_thread_and_ends_with_a_final_summary() {
    let dir = TempDir::new("profile-run");
    let guard = start(Some(settings(&dir))).unwrap().unwrap();
    let counters = guard.counters();
    let path = guard.path().to_path_buf();
    assert_eq!(path, dir.path().join("profile/run-1700000000.jsonl"));
    counters.record(
        [10, 20, 30, 40],
        PresentStats {
            bytes: 99,
            cells: 3,
        },
        Context::default(),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while lines(&path).iter().filter(|l| kind(l) == "sample").count() < 3 {
        assert!(Instant::now() < deadline, "no samples came");
        thread::sleep(Duration::from_millis(5));
    }
    drop(guard);
    let all = lines(&path);
    assert_eq!(kind(&all[0]), "run");
    assert_eq!(kind(all.last().unwrap()), "summary");
    assert_eq!(
        all.last()
            .unwrap()
            .get("final")
            .and_then(ccworld_json::Value::as_bool),
        Some(true)
    );
    let frames: u64 = all
        .iter()
        .filter(|l| kind(l) == "sample")
        .filter_map(|l| l.get("frames")?.as_u64())
        .sum();
    assert_eq!(frames, 1);
    let sealed = fs::read_to_string(&path).unwrap();
    thread::sleep(Duration::from_millis(60));
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        sealed,
        "the thread kept writing"
    );
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn the_thread_is_named_and_stops_when_the_guard_goes() {
    let dir = TempDir::new("profile-thread");
    let guard = start(Some(settings(&dir))).unwrap().unwrap();
    let handle = guard.thread.as_ref().unwrap();
    assert_eq!(handle.thread().name(), Some(THREAD));
    assert!(!handle.is_finished());
    let started = Instant::now();
    drop(guard);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn starting_keeps_only_the_newest_fifty_runs() {
    let dir = TempDir::new("profile-retain");
    let settings = settings(&dir);
    for start_s in 100..160 {
        fs::write(settings.dir.join(file_name(start_s)), "").unwrap();
    }
    let runs = settings.dir.clone();
    let guard = start(Some(settings)).unwrap().unwrap();
    drop(guard);
    let left = list(&runs);
    assert_eq!(left.len(), KEEP_RUNS);
    assert_eq!(left.first(), Some(&runs.join(file_name(111))));
    assert_eq!(left.last(), Some(&runs.join(file_name(1_700_000_000))));
}

#[test]
fn the_debug_logs_busy_time_is_read_and_written() {
    let dir = TempDir::new("profile-log");
    let busy = Arc::new(AtomicU64::new(7_000_000));
    let mut settings = settings(&dir);
    let seen = Arc::clone(&busy);
    settings.log_busy_ns = Some(Box::new(move || seen.load(Ordering::SeqCst)));
    let guard = start(Some(settings)).unwrap().unwrap();
    let path = guard.path().to_path_buf();
    drop(guard);
    let all = lines(&path);
    assert_eq!(
        all[0].get("debug").and_then(ccworld_json::Value::as_bool),
        Some(true)
    );
    let summary = all.last().unwrap();
    assert_eq!(
        summary
            .get("log_busy_us")
            .and_then(ccworld_json::Value::as_u64),
        Some(7_000)
    );
}

#[test]
fn a_directory_that_cannot_hold_a_file_is_an_error_and_starts_no_thread() {
    let dir = TempDir::new("profile-missing");
    let mut settings = settings(&dir);
    settings.dir = dir.path().join("not-made");
    assert!(start(Some(settings)).is_err());
}

#[test]
fn nothing_of_the_machine_or_the_person_is_in_a_run_file() {
    let dir = TempDir::new("profile-privacy");
    let name = "zoltan";
    // A commit hash in the file must not be able to spell the name.
    assert!(!name.chars().all(|c| c.is_ascii_hexdigit()));
    let home = dir.path().join(format!("home/{name}"));
    fs::create_dir_all(&home).unwrap();
    let runs = home.join(".local/state/ccworld/profile");
    fs::create_dir_all(&runs).unwrap();
    let mut settings = settings(&dir);
    settings.dir = runs;
    let guard = start(Some(settings)).unwrap().unwrap();
    let path = guard.path().to_path_buf();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !a_whole_sample_is_in(&path) {
        assert!(Instant::now() < deadline, "no sample came");
        thread::sleep(Duration::from_millis(5));
    }
    drop(guard);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.lines().count() >= 3);
    for secret in [
        home.to_string_lossy().as_ref(),
        name,
        ".local",
        "ccworld/profile",
        "/",
    ] {
        assert!(!text.contains(secret), "{secret:?} in {text}");
    }
}

#[test]
fn a_footprint_program_is_asked_every_11_samples_and_a_file_every_one() {
    let tool = footprint_source(Footprint::Tool(PathBuf::from("/usr/bin/true")));
    assert_eq!((tool.every, tool.spawns), (FOOTPRINT_EVERY, true));
    assert_eq!(FOOTPRINT_EVERY, 11);
    let dir = crate::testutil::TempDir::new("profile-footprint");
    let status = dir.path().join("status");
    std::fs::write(&status, "RssAnon: 3 kB\nVmSwap: 1 kB\n").unwrap();
    let mut file = footprint_source(Footprint::Status(status));
    assert_eq!(
        (file.every, file.spawns, (file.read)()),
        (1, false, Some(4096))
    );
}
