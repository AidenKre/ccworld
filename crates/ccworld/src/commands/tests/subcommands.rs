//! Tests for the subcommands that do not open a terminal: hook, statusline, setup, bench.

use super::*;
use crate::bench::sizes::SIZES;
use crate::sys::{read_capped, read_capped_bytes};

fn text_of(path: impl AsRef<Path>) -> String {
    read_capped(path.as_ref(), 1 << 20).unwrap().unwrap()
}

fn bytes_of(path: &Path) -> Vec<u8> {
    read_capped_bytes(path, 1 << 20).unwrap().unwrap()
}

const PERMISSION: &str = concat!(
    r#"{"session_id":"s1","transcript_path":"/srv/a/s1.jsonl","cwd":"/srv/a","#,
    r#""hook_event_name":"PermissionRequest","tool_name":"Bash","#,
    r#""tool_input":{"command":"ls"}}"#
);

#[test]
fn hook_appends_one_event_line_and_prints_nothing() {
    let w = World::new();
    let done = run(&w, PERMISSION, &["hook"]);
    assert_eq!(
        (done.code, done.out.as_str(), done.err.as_str()),
        (0, "", "")
    );
    let file = w.state().join("events/s1.jsonl");
    let text = text_of(file);
    assert_eq!(text.lines().count(), 1);
    assert!(text.contains("PermissionRequest"), "{text}");
    assert!(text.contains("1700000000000"), "{text}");
}

#[test]
fn hook_with_extra_arguments_still_exits_0_and_drains_stdin() {
    let w = World::new();
    let mut stdin = PERMISSION.as_bytes();
    let done = run_with(
        w.env(),
        w.uid,
        &mut stdin,
        false,
        &no_terminal,
        &["hook", "extra"],
    );
    assert_eq!(
        (done.code, done.out.as_str(), done.err.as_str()),
        (0, "", "")
    );
    assert_eq!(stdin, b"");
}

#[test]
fn hook_that_panics_drains_stdin() {
    let w = World::new();
    let mut stdin = PERMISSION.as_bytes();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let clock = || 5;
    let mut ctx = Ctx {
        env: w.env(),
        stdin: &mut stdin,
        stdout: &mut out,
        stderr: &mut err,
        now_ms: &clock,
        exe: PathBuf::new(),
        uid: w.uid,
        stdin_tty: false,
        stdout_tty: false,
        proc_exists: false,
        open: &no_terminal,
        end_by_signal: &|_| {},
    };
    assert_eq!(hook(&mut ctx, &|_, _, _| panic!("a step failed")), 0);
    assert_eq!(stdin, b"");
}

#[test]
fn hook_without_home_exits_0_silently_and_drains_stdin() {
    let mut stdin = PERMISSION.as_bytes();
    let done = run_with(
        BTreeMap::new(),
        1,
        &mut stdin,
        false,
        &no_terminal,
        &["hook"],
    );
    assert_eq!(
        (done.code, done.out.as_str(), done.err.as_str()),
        (0, "", "")
    );
    assert_eq!(stdin, b"");
}

#[test]
fn hook_in_a_refused_state_directory_writes_nothing() {
    let w = World::new();
    fs::create_dir_all(w.state()).unwrap();
    fs::set_permissions(w.state(), fs::Permissions::from_mode(0o777)).unwrap();
    let done = run(&w, PERMISSION, &["hook"]);
    assert_eq!((done.code, done.out.as_str()), (0, ""));
    assert!(!w.state().join("events").exists());
}

#[test]
fn hook_that_panics_still_exits_0_with_nothing_written() {
    let w = World::new();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let clock = || 5;
    let mut ctx = Ctx {
        env: w.env(),
        stdin: &mut io::empty(),
        stdout: &mut out,
        stderr: &mut err,
        now_ms: &clock,
        exe: PathBuf::new(),
        uid: w.uid,
        stdin_tty: false,
        stdout_tty: false,
        proc_exists: false,
        open: &no_terminal,
        end_by_signal: &|_| {},
    };
    let ran = Cell::new(false);
    let code = hook(&mut ctx, &|_, _, _| {
        ran.set(true);
        panic!("a step failed");
    });
    assert!(ran.get());
    assert_eq!(code, 0);
    assert!(out.is_empty() && err.is_empty());
}

const USAGE_JSON: &str =
    r#"{"session_id":"s-1","rate_limits":{"five_hour":{"used_percentage":61,"resets_at":1000}}}"#;

#[test]
fn statusline_echoes_through_the_original_and_saves_the_snapshot() {
    let w = World::new();
    let done = run(&w, USAGE_JSON, &["statusline", "--", "cat"]);
    assert_eq!((done.code, done.out.as_str()), (0, USAGE_JSON));
    let saved = text_of(w.state().join("statusline/s-1.json"));
    assert!(saved.contains("\"pct\":61"), "{saved}");
}

/// Yields `x` up to `len` bytes without holding them, and counts what was taken.
struct Endless {
    len: u64,
    pos: u64,
}

impl Read for Endless {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = buf.len().min(usize::try_from(self.len - self.pos).unwrap());
        buf.iter_mut().take(n).for_each(|b| *b = b'x');
        self.pos += n as u64;
        Ok(n)
    }
}

#[test]
fn statusline_cuts_the_original_at_the_input_cap_and_reads_the_rest() {
    let w = World::new();
    let mut stdin = Endless {
        len: MAX_STATUSLINE_INPUT + 5,
        pos: 0,
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let clock = || 5;
    let mut ctx = Ctx {
        env: w.env(),
        stdin: &mut stdin,
        stdout: &mut out,
        stderr: &mut err,
        now_ms: &clock,
        exe: PathBuf::new(),
        uid: w.uid,
        stdin_tty: false,
        stdout_tty: false,
        proc_exists: false,
        open: &no_terminal,
        end_by_signal: &|_| {},
    };
    assert_eq!(statusline(&mut ctx, Some("wc -c")), 0);
    let counted = String::from_utf8(out).unwrap();
    assert_eq!(counted.trim(), MAX_STATUSLINE_INPUT.to_string());
    assert_eq!(stdin.pos, MAX_STATUSLINE_INPUT + 5);
}

#[test]
fn statusline_returns_the_originals_exit_status() {
    let w = World::new();
    assert_eq!(run(&w, "", &["statusline", "--", "exit 3"]).code, 3);
}

#[test]
fn statusline_without_home_still_runs_the_original() {
    let done = run_with(
        BTreeMap::from([("PATH".to_string(), "/bin:/usr/bin".to_string())]),
        1,
        &mut USAGE_JSON.as_bytes(),
        false,
        &no_terminal,
        &["statusline", "--", "cat"],
    );
    assert_eq!((done.code, done.out.as_str()), (0, USAGE_JSON));
}

#[test]
fn statusline_with_no_original_prints_nothing() {
    let w = World::new();
    let done = run(&w, USAGE_JSON, &["statusline"]);
    assert_eq!((done.code, done.out.as_str()), (0, ""));
}

#[test]
fn setup_then_remove_restores_the_settings_byte_for_byte() {
    let w = World::new();
    let file = w
        .dir
        .write(".claude/settings.json", "{\"theme\":\"dark\"}\n");
    let before = bytes_of(&file);
    let added = run(&w, "", &["setup", "--yes"]);
    assert_eq!(added.code, 0, "{}", added.out);
    let installed = text_of(&file);
    assert!(installed.contains("/opt/bin/ccworld"), "{installed}");
    let removed = run(&w, "", &["setup", "--remove", "--yes"]);
    assert_eq!(removed.code, 0, "{}", removed.out);
    assert_eq!(bytes_of(&file), before);
}

#[test]
fn setup_asks_on_standard_input() {
    let w = World::new();
    let file = w.dir.write(".claude/settings.json", "{}\n");
    let declined = run(&w, "n\n", &["setup"]);
    assert_eq!(declined.code, 0);
    assert_eq!(text_of(&file), "{}\n");
    run(&w, "n\ny\n", &["setup"]);
    assert!(text_of(&file).contains("hook"));
}

#[test]
fn setup_without_home_fails_on_stderr() {
    let done = run_with(
        BTreeMap::new(),
        1,
        &mut io::empty(),
        false,
        &no_terminal,
        &["setup"],
    );
    assert_eq!(done.code, 1);
    assert!(done.err.contains("HOME"), "{}", done.err);
}

#[test]
fn a_bad_command_line_gives_2_with_the_usage_on_stderr() {
    let w = World::new();
    let done = run(&w, "", &["bogus"]);
    assert_eq!(done.code, 2);
    assert_eq!(done.out, "");
    assert!(
        done.err.contains("bogus") && done.err.contains(USAGE),
        "{}",
        done.err
    );
}

#[test]
fn bench_writes_a_report_line_and_a_start_up_line() {
    let w = World::new();
    let done = run(&w, "", &["bench", "--frames", "2"]);
    assert_eq!(done.code, 0);
    assert!(done.out.starts_with("frames 2 "), "{}", done.out);
    // The frames' lines, then a table of 12 lines of parts for each of the two fleets.
    let frames = 8 + 3 * SIZES.len();
    assert_eq!(done.out.lines().count(), frames + 2 * 12);
    let line = |n: usize| done.out.lines().nth(n).unwrap_or_default().to_string();
    assert!(line(1).starts_with("start-up frames 30"));
    assert!(line(2).starts_with("full · frames 2 "));
    assert!(line(3).starts_with("full · start-up frames 30"));
    assert!(line(4).starts_with("size 136x40 · scene µs "));
    assert!(line(frames).starts_with("parts · basic 272x80 · "));
    assert!(line(frames + 12).starts_with("parts · full 272x80 · "));
}

#[test]
fn bench_at_10_fps_paints_two_frames_a_tick() {
    let w = World::new();
    let done = run(&w, "", &["bench", "--frames", "1", "--fps", "10"]);
    assert_eq!(done.code, 0);
    assert!(done.out.starts_with("frames 2 "), "{}", done.out);
}

#[test]
fn bench_live_runs_in_a_directory_that_is_removed_afterwards() {
    let w = World::new();
    let scratch = w.dir.path().join("scratch");
    fs::create_dir(&scratch).unwrap();
    let mut env = w.env();
    env.insert("TMPDIR".to_string(), scratch.display().to_string());
    let done = run_with(
        env,
        w.uid,
        &mut io::empty(),
        false,
        &no_terminal,
        &["bench", "--frames", "1", "--live", "1", "--size", "136x40"],
    );
    assert_eq!(done.code, 0, "{}", done.err);
    assert!(done.out.contains("live: first frame"), "{}", done.out);
    // One second is about five ticks; the default minute would show about three hundred.
    let frames: u32 = done
        .out
        .lines()
        .find_map(|line| line.strip_prefix("live: "))
        .and_then(|live| live.split(" · ").find_map(|f| f.strip_prefix("frames ")))
        .and_then(|n| n.parse().ok())
        .unwrap_or(u32::MAX);
    assert!((1..40).contains(&frames), "{}", done.out);
    assert_eq!(fs::read_dir(&scratch).unwrap().count(), 0);
}

#[test]
fn bench_live_refuses_a_directory_somebody_made_first_and_writes_through_no_link() {
    let w = World::new();
    let scratch = w.dir.path().join("scratch");
    let victim = w.dir.path().join("victim.txt");
    fs::write(&victim, "precious").unwrap();
    // The directory name is the pid, so another user can make it ahead of time.
    let planted = scratch.join(format!("ccworld-bench-{}", std::process::id()));
    fs::create_dir_all(planted.join("state/events")).unwrap();
    std::os::unix::fs::symlink(&victim, planted.join("state/events/live-000.jsonl")).unwrap();
    let mut env = w.env();
    env.insert("TMPDIR".to_string(), scratch.display().to_string());
    let done = run_with(
        env,
        w.uid,
        &mut io::empty(),
        false,
        &no_terminal,
        &["bench", "--frames", "1", "--live", "1", "--size", "136x40"],
    );
    assert_eq!(text_of(&victim), "precious");
    assert_eq!(done.code, 1);
    assert!(done.err.contains("live bench failed"), "{}", done.err);
    assert!(fs::symlink_metadata(&planted).is_ok(), "not ours to remove");
}

#[test]
fn bench_live_failure_is_reported_on_stderr() {
    let w = World::new();
    let mut env = w.env();
    env.insert("TMPDIR".to_string(), "/nonexistent/scratch".to_string());
    let done = run_with(
        env,
        w.uid,
        &mut io::empty(),
        false,
        &no_terminal,
        &["bench", "--frames", "1", "--live", "1", "--size", "136x40"],
    );
    assert_eq!(done.code, 1);
    assert!(done.err.contains("live bench failed"), "{}", done.err);
}

const SAVED: &str = concat!(
    r#"{"v":1,"ts":1699999999000,"session":"a","#,
    r#""five_hour":{"pct":61,"resets_at":1000},"seven_day":{"pct":5,"resets_at":2000}}"#
);

#[test]
fn usage_prints_the_saved_snapshot_as_one_line_and_exits_0() {
    let w = World::new();
    w.dir.write(".local/state/ccworld/statusline/a.json", SAVED);
    let done = run(&w, "", &["usage", "--json"]);
    assert_eq!((done.code, done.err.as_str()), (0, ""));
    assert_eq!(
        done.out,
        concat!(
            r#"{"five_hour":{"used_percentage":61,"resets_at":1000},"#,
            r#""seven_day":{"used_percentage":5,"resets_at":2000},"age_ms":1000}"#,
            "\n"
        )
    );
}

#[test]
fn usage_reads_what_the_statusline_command_saved() {
    let w = World::new();
    run(&w, USAGE_JSON, &["statusline"]);
    let done = run(&w, "", &["usage", "--json"]);
    assert_eq!(done.code, 0);
    assert_eq!(
        done.out,
        "{\"five_hour\":{\"used_percentage\":61,\"resets_at\":1000},\"age_ms\":0}\n"
    );
}

#[test]
fn usage_without_a_state_directory_prints_an_empty_object_and_makes_none() {
    let w = World::new();
    let done = run(&w, "", &["usage", "--json"]);
    assert_eq!(
        (done.code, done.out.as_str(), done.err.as_str()),
        (0, "{}\n", "")
    );
    assert!(!w.state().exists());
}

#[test]
fn usage_without_saved_snapshots_prints_an_empty_object() {
    let w = World::new();
    fs::create_dir_all(w.state().join("statusline")).unwrap();
    fs::set_permissions(w.state(), fs::Permissions::from_mode(0o700)).unwrap();
    let done = run(&w, "", &["usage", "--json"]);
    assert_eq!((done.code, done.out.as_str()), (0, "{}\n"));
}

#[test]
fn usage_without_home_prints_an_empty_object() {
    let w = World::new();
    let done = run_with(
        BTreeMap::new(),
        w.uid,
        &mut io::empty(),
        false,
        &no_terminal,
        &["usage", "--json"],
    );
    assert_eq!(
        (done.code, done.out.as_str(), done.err.as_str()),
        (0, "{}\n", "")
    );
}

#[test]
fn usage_will_not_read_a_state_directory_others_can_read() {
    let w = World::new();
    w.dir.write(".local/state/ccworld/statusline/a.json", SAVED);
    fs::set_permissions(w.state(), fs::Permissions::from_mode(0o755)).unwrap();
    let done = run(&w, "", &["usage", "--json"]);
    assert_eq!((done.code, done.out.as_str()), (0, "{}\n"));
    // One line, so a polling script can tell a refusal from no data.
    assert_eq!(
        done.err,
        "ccworld: state directory is not private to you; plan usage not read\n"
    );
}

#[test]
fn usage_without_json_is_a_usage_error() {
    let w = World::new();
    let done = run(&w, "", &["usage"]);
    assert_eq!((done.code, done.out.as_str()), (2, ""));
    assert!(done.err.contains("usage: ccworld"), "{}", done.err);
}

#[test]
fn status_keeps_a_byte_and_turns_anything_else_into_1() {
    assert_eq!((status(0), status(3), status(255)), (0, 3, 255));
    assert_eq!((status(256), status(-1)), (1, 1));
}

#[test]
fn temp_dir_is_tmpdir_else_tmp() {
    let with = BTreeMap::from([("TMPDIR".to_string(), "/x/y".to_string())]);
    assert_eq!(temp_dir(&with), PathBuf::from("/x/y"));
    assert_eq!(temp_dir(&BTreeMap::new()), PathBuf::from("/tmp"));
}
