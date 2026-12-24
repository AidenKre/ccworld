//! The profiler as a whole run uses it: the flag and the variable, the run file `run_fleet`
//! leaves, and the commands that must never start one. In-process over a fake terminal, in a
//! scratch home directory; the debug log and the panic hook are process-wide, so the tests take
//! turns.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use ccworld::commands::{Ctx, run_args};
use ccworld_json::{Value, parse};
use ccworld_term::{Caps, Frame, Input, Key, Notification, Terminal};

#[cfg(test)]
#[path = "support/scratch.rs"]
mod scratch;

use scratch::Scratch;

static TURN: Mutex<()> = Mutex::new(());

/// Takes the turn; a test that failed while holding it does not stop the others.
fn turn() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A scratch home directory, removed on drop.
struct Home(Scratch);

impl Home {
    fn new(tag: &str) -> io::Result<Home> {
        Ok(Home(Scratch::new(tag)?))
    }

    fn dir(&self) -> &Path {
        self.0.path()
    }

    fn profile_dir(&self) -> PathBuf {
        self.dir().join(".local/state/ccworld/profile")
    }
}

/// A terminal that asks to quit at once.
struct Quits;

impl Terminal for Quits {
    fn size(&self) -> (u16, u16) {
        (136, 40)
    }
    fn caps(&self) -> Caps {
        Caps::default()
    }
    fn poll_input(&mut self, _: Duration) -> Vec<Input> {
        vec![Input::Key(Key::Char('q'))]
    }
    fn present(&mut self, _: &Frame) -> io::Result<()> {
        Ok(())
    }
    /// Tells of one write of 7 microseconds as soon as it is asked.
    fn time_writes(&mut self, timer: ccworld_term::WriteTimer) {
        timer(Duration::from_micros(7));
    }
    fn notify(&mut self, _: &Notification) -> io::Result<()> {
        Ok(())
    }
    fn focus_session(&mut self, _: u32) {}
    fn request_focused(&mut self, _: &[u32]) {}
    fn remote_status(&self) -> Option<String> {
        None
    }
    fn signalled(&self) -> Option<i32> {
        None
    }
}

/// What a run gave back.
struct Done {
    code: u8,
    stdout: String,
    stderr: String,
    opened: bool,
}

/// Runs `ccworld args` in `home` with `extra` added to an environment that finds `ps`, and with
/// `/proc` as the machine has it.
fn run(home: &Home, extra: &[(&str, &str)], args: &[&str], proc_exists: bool) -> io::Result<Done> {
    let mut env = BTreeMap::from([
        ("HOME".to_string(), home.dir().display().to_string()),
        ("PATH".to_string(), "/bin:/usr/bin".to_string()),
    ]);
    env.extend(
        extra
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string())),
    );
    let uid = fs::metadata(home.dir())?.uid();
    let opened = AtomicBool::new(false);
    let open = |_: &ccworld_term::OpenArgs| -> io::Result<Box<dyn Terminal>> {
        opened.store(true, Ordering::SeqCst);
        Ok(Box::new(Quits))
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let clock = || 1_700_000_000_000;
    let mut ctx = Ctx {
        env,
        stdin: &mut io::empty(),
        stdout: &mut out,
        stderr: &mut err,
        now_ms: &clock,
        exe: PathBuf::new(),
        uid,
        stdin_tty: true,
        stdout_tty: true,
        proc_exists,
        open: &open,
        end_by_signal: &|_| {},
    };
    let args: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
    let code = run_args(&args, &mut ctx);
    // The panic hook a debug run installs stays in the process; put the default back.
    drop(std::panic::take_hook());
    Ok(Done {
        code,
        stdout: String::from_utf8_lossy(&out).into_owned(),
        stderr: String::from_utf8_lossy(&err).into_owned(),
        opened: opened.load(Ordering::SeqCst),
    })
}

/// The lines of the one run file in `dir`, parsed.
fn run_file(dir: &Path) -> io::Result<(PathBuf, Vec<Value>)> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        files.push(entry?.path());
    }
    assert_eq!(files.len(), 1, "{files:?}");
    let path = files.remove(0);
    let text = fs::read_to_string(&path)?;
    let mut lines = Vec::new();
    for line in text.lines() {
        lines.push(parse(line).map_err(|e| io::Error::other(format!("{e:?}")))?);
    }
    Ok((path, lines))
}

fn text<'a>(line: &'a Value, name: &str) -> Option<&'a str> {
    line.get(name)?.as_str()
}

#[test]
fn the_flag_leaves_a_private_run_file_named_by_the_start_with_a_header_and_a_final_summary() {
    let _turn = turn();
    for (tag, proc_exists, source) in [("ps", false, "ps"), ("proc", true, "proc")] {
        if proc_exists && !Path::new("/proc/self/stat").exists() {
            continue;
        }
        let home = Home::new(tag).unwrap();
        let done = run(&home, &[], &["--profile"], proc_exists).unwrap();
        assert_eq!((done.code, done.opened), (0, true), "{}", done.stderr);
        let (path, lines) = run_file(&home.profile_dir()).unwrap();
        assert_eq!(path.file_name().unwrap(), "run-1700000000.jsonl", "{tag}");
        let mode = |p: &Path| fs::metadata(p).unwrap().mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(&home.profile_dir()), 0o700);
        assert_eq!(text(&lines[0], "kind"), Some("run"));
        assert_eq!(text(&lines[0], "cpu_source"), Some(source));
        assert_eq!(
            lines[0].get("start_s").and_then(Value::as_u64),
            Some(1_700_000_000)
        );
        assert_eq!(lines[0].get("debug").and_then(Value::as_bool), Some(false));
        let last = lines.last().unwrap();
        assert_eq!(text(last, "kind"), Some("summary"));
        assert_eq!(last.get("final").and_then(Value::as_bool), Some(true));
        assert!(last.get("self_rss_est").is_some());
        assert_eq!(last.get("log_busy_us"), None);
        let of = |name| last.get(name).and_then(Value::as_u64);
        assert_eq!(
            (of("writes"), of("write_mean_us"), of("write_max_us")),
            (Some(1), Some(7), Some(7))
        );
    }
}

#[test]
fn the_variable_asks_for_a_profile_and_run_takes_the_flag_too() {
    let _turn = turn();
    for (tag, extra, args) in [
        ("var", vec![("CCWORLD_PROFILE", "1")], vec![]),
        ("run", vec![], vec!["run", "--profile"]),
        ("before", vec![], vec!["--profile", "run"]),
    ] {
        let home = Home::new(tag).unwrap();
        let done = run(&home, &extra, &args, false).unwrap();
        assert_eq!(done.code, 0, "{tag}: {}", done.stderr);
        let (_, lines) = run_file(&home.profile_dir()).unwrap();
        assert!(lines.len() >= 2, "{tag}");
    }
}

#[test]
fn the_state_directory_override_moves_the_profile_with_it() {
    let _turn = turn();
    let home = Home::new("state").unwrap();
    let state = home.dir().join("elsewhere");
    let extra = [("CCWORLD_STATE_DIR", state.to_str().unwrap())];
    let done = run(&home, &extra, &["--profile"], false).unwrap();
    assert_eq!(done.code, 0, "{}", done.stderr);
    assert!(!home.profile_dir().exists());
    let (path, _) = run_file(&state.join("profile")).unwrap();
    assert!(path.starts_with(&state));
}

#[test]
fn without_the_flag_or_with_a_variable_that_means_off_nothing_is_made() {
    let _turn = turn();
    for (tag, extra) in [
        ("none", vec![]),
        ("zero", vec![("CCWORLD_PROFILE", "0")]),
        ("empty", vec![("CCWORLD_PROFILE", "")]),
        ("word", vec![("CCWORLD_PROFILE", "yes")]),
    ] {
        let home = Home::new(tag).unwrap();
        let done = run(&home, &extra, &[], false).unwrap();
        assert_eq!((done.code, done.opened), (0, true), "{tag}");
        assert!(!home.profile_dir().exists(), "{tag}");
    }
}

#[test]
fn a_profile_beside_a_debug_log_reads_the_logs_busy_time() {
    let _turn = turn();
    let home = Home::new("both").unwrap();
    let done = run(&home, &[], &["--debug", "--profile"], false).unwrap();
    assert_eq!(done.code, 0, "{}", done.stderr);
    let (_, lines) = run_file(&home.profile_dir()).unwrap();
    assert_eq!(lines[0].get("debug").and_then(Value::as_bool), Some(true));
    let last = lines.last().unwrap();
    assert!(last.get("log_busy_us").and_then(Value::as_u64).is_some());
}

#[test]
fn a_machine_with_neither_proc_nor_ps_is_told_so_before_anything_is_drawn() {
    let _turn = turn();
    let home = Home::new("noreader").unwrap();
    let extra = [("PATH", "/nonexistent")];
    let done = run(&home, &extra, &["--profile"], false).unwrap();
    assert_eq!((done.code, done.opened), (1, false));
    assert!(done.stderr.contains("needs /proc or ps"), "{}", done.stderr);
    assert!(!home.profile_dir().exists());
}

#[test]
fn a_profile_directory_that_cannot_be_used_is_a_reason_not_a_crash() {
    let _turn = turn();
    let home = Home::new("blocked").unwrap();
    let state = home.dir().join(".local/state/ccworld");
    fs::create_dir_all(&state).unwrap();
    fs::set_permissions(&state, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    fs::write(home.profile_dir(), "a file where the directory belongs").unwrap();
    let done = run(&home, &[], &["--profile"], false).unwrap();
    assert_eq!((done.code, done.opened), (1, false));
    assert!(
        done.stderr.contains("profiler cannot be started"),
        "{}",
        done.stderr
    );
}

#[test]
fn the_commands_that_run_inside_claude_never_start_one() {
    let _turn = turn();
    for (tag, args) in [
        ("hook", vec!["hook"]),
        ("statusline", vec!["statusline"]),
        ("keeper-hook", vec!["keeper-hook", "status"]),
        ("status", vec!["status", "--json"]),
        ("version", vec!["--version"]),
    ] {
        let home = Home::new(tag).unwrap();
        run(&home, &[("CCWORLD_PROFILE", "1")], &args, false).unwrap();
        assert!(!home.profile_dir().exists(), "{tag}");
        assert!(
            !home.dir().join(".local/state/ccworld/profile").exists(),
            "{tag}"
        );
    }
}

#[test]
fn nothing_of_the_home_directory_or_the_machine_is_in_the_run_file() {
    let _turn = turn();
    let home = Home::new("private").unwrap();
    run(&home, &[], &["--profile"], false).unwrap();
    let (path, _) = run_file(&home.profile_dir()).unwrap();
    let text = fs::read_to_string(path).unwrap();
    let home_text = home.dir().display().to_string();
    assert!(!text.contains(&home_text), "{text}");
    assert!(!text.contains(".local"), "{text}");
    assert!(!text.contains('/'), "{text}");
}

/// The `profile:` line a live bench printed, parsed.
fn bench_profile_line(done: &Done) -> Option<Value> {
    let line = done
        .stdout
        .lines()
        .find_map(|l| l.strip_prefix("profile: "))?;
    parse(line).ok()
}

#[test]
fn a_live_bench_with_the_variable_profiles_its_run_and_prints_the_final_summary() {
    let _turn = turn();
    let home = Home::new("bench").unwrap();
    let tmp = home.dir().join("tmp");
    fs::create_dir(&tmp).unwrap();
    let extra = [("CCWORLD_PROFILE", "1"), ("TMPDIR", tmp.to_str().unwrap())];
    let args = ["bench", "--frames", "1", "--live", "2", "--size", "136x40"];
    let done = run(&home, &extra, &args, false).unwrap();
    assert_eq!(done.code, 0, "{}", done.stderr);
    let summary = bench_profile_line(&done).expect(&done.stdout);
    assert_eq!(text(&summary, "kind"), Some("summary"));
    assert_eq!(summary.get("final").and_then(Value::as_bool), Some(true));
    // About ten frames of the real app, each timed by the profiler.
    let frames = summary.get("frames").and_then(Value::as_u64).unwrap();
    assert!((5..40).contains(&frames), "{frames}");
    assert!(summary.get("frame_p99_us").is_some());
    assert!(summary.get("rss_mean").is_some());
    // The bench's own directory goes, and nothing lands in the home's state directory.
    assert_eq!(fs::read_dir(&tmp).unwrap().count(), 0);
    assert!(!home.profile_dir().exists());
}

#[test]
fn a_live_bench_without_the_variable_starts_no_profiler_and_prints_no_profile_line() {
    let _turn = turn();
    let home = Home::new("bench-off").unwrap();
    let tmp = home.dir().join("tmp");
    fs::create_dir(&tmp).unwrap();
    let extra = [("TMPDIR", tmp.to_str().unwrap())];
    let args = ["bench", "--frames", "1", "--live", "1", "--size", "136x40"];
    let done = run(&home, &extra, &args, false).unwrap();
    assert_eq!(done.code, 0, "{}", done.stderr);
    assert!(done.stdout.contains("live: first frame"), "{}", done.stdout);
    assert!(!done.stdout.contains("profile:"), "{}", done.stdout);
}

#[test]
fn a_live_bench_asked_to_profile_on_a_machine_with_no_reader_says_so_and_cleans_up() {
    let _turn = turn();
    let home = Home::new("bench-noreader").unwrap();
    let tmp = home.dir().join("tmp");
    fs::create_dir(&tmp).unwrap();
    let extra = [
        ("CCWORLD_PROFILE", "1"),
        ("PATH", "/nonexistent"),
        ("TMPDIR", tmp.to_str().unwrap()),
    ];
    let args = ["bench", "--frames", "1", "--live", "1", "--size", "136x40"];
    let done = run(&home, &extra, &args, false).unwrap();
    assert_eq!(done.code, 1);
    assert!(done.stderr.contains("needs /proc or ps"), "{}", done.stderr);
    assert_eq!(fs::read_dir(&tmp).unwrap().count(), 0);
}
