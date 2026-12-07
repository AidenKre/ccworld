//! Adversarial tests of the built binary's `hook` and `statusline` (spec R2, R3): sizes at and
//! past the caps, concurrent writers, hostile session ids and state directories.

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, SystemTime};

/// A scratch directory, removed on drop.
struct TempDir(PathBuf);

#[cfg(test)]
impl TempDir {
    fn new(tag: &str) -> TempDir {
        let dir = std::env::temp_dir().join(format!("ccw-hunt-hs-{tag}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    fn state(&self) -> PathBuf {
        self.0.join(".local/state/ccworld")
    }

    fn events(&self) -> PathBuf {
        self.state().join("events")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// The binary with HOME at `home` and only PATH and the coverage variables kept.
fn ccworld(home: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ccworld"));
    cmd.env_clear()
        .args(args)
        .current_dir(home)
        .env("HOME", home);
    for (key, value) in std::env::vars() {
        let coverage = key == "LLVM_PROFILE_FILE" || key.starts_with("CARGO_LLVM_COV");
        if key == "PATH" || coverage {
            cmd.env(key, value);
        }
    }
    cmd
}

/// Runs `cmd` feeding `input` from a thread; also returns how many bytes the child accepted.
#[cfg(test)]
fn feed(cmd: &mut Command, input: Vec<u8>) -> (Output, usize) {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || {
        let mut sent = 0;
        for chunk in input.chunks(64 * 1024) {
            match pipe.write_all(chunk) {
                Ok(()) => sent += chunk.len(),
                Err(_) => break,
            }
        }
        sent
    });
    let out = child.wait_with_output().unwrap();
    (out, writer.join().unwrap())
}

fn hook_json(event: &str, session: &str, extra: &str) -> String {
    format!(r#"{{"hook_event_name":"{event}","session_id":"{session}"{extra}}}"#)
}

fn lines_of(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .map_or_else(|_| Vec::new(), |t| t.lines().map(str::to_string).collect())
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir).map_or_else(
        |_| Vec::new(),
        |it| {
            it.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        },
    );
    names.sort();
    names
}

/// No file names: what an empty or missing directory holds.
const NONE: [String; 0] = [];

#[cfg(test)]
fn age(path: &Path, days: u64) {
    let when = SystemTime::now() - Duration::from_secs(days * 24 * 3600);
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(when)
        .unwrap();
}

#[test]
fn twenty_concurrent_hooks_for_one_session_append_twenty_whole_lines() {
    let dir = TempDir::new("race");
    let children: Vec<_> = (0..20)
        .map(|i| {
            let body = hook_json(
                "PreToolUse",
                "sess-race",
                &format!(r#","tool_name":"T{i}""#),
            );
            let mut child = ccworld(&dir.0, &["hook"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(body.as_bytes())
                .unwrap();
            child
        })
        .collect();
    for child in children {
        let out = child.wait_with_output().unwrap();
        assert_eq!((out.status.code(), out.stdout.len()), (Some(0), 0));
    }
    let lines = lines_of(&dir.events().join("sess-race.jsonl"));
    assert_eq!(lines.len(), 20, "{lines:?}");
    let mut tools = Vec::new();
    for line in &lines {
        let event = ccworld_json::parse(line).unwrap_or_else(|e| panic!("{line}: {e:?}"));
        let text = |key: &str| event.get(key).and_then(|v| v.as_str()).map(str::to_string);
        assert_eq!(text("session").as_deref(), Some("sess-race"), "{line}");
        tools.push(text("tool"));
    }
    tools.sort();
    let mut want: Vec<_> = (0..20).map(|i| Some(format!("T{i}"))).collect();
    want.sort();
    assert_eq!(tools, want, "every event once, none lost or doubled");
}

#[test]
fn a_session_id_that_climbs_out_of_the_events_dir_writes_nowhere() {
    let dir = TempDir::new("climb");
    for id in [
        "../escape",
        "a/b",
        "..",
        ".",
        "",
        "x\\u0000y",
        "sess\\nnext",
    ] {
        let (out, _) = feed(
            &mut ccworld(&dir.0, &["hook"]),
            hook_json("Stop", id, "").into_bytes(),
        );
        assert_eq!((out.status.code(), out.stdout.len()), (Some(0), 0), "{id}");
    }
    assert_eq!(names_in(&dir.events()), NONE);
    assert!(names_in(&dir.state()).iter().all(|n| n == "events"));
    assert_eq!(names_in(&dir.0), [".local"]);
}

#[test]
fn a_payload_nested_a_hundred_thousand_deep_exits_0_and_leaves_no_broken_line() {
    let dir = TempDir::new("deep");
    let mut body = br#"{"hook_event_name":"Stop","session_id":"sess-d","x":"#.to_vec();
    body.extend(std::iter::repeat_n(b'[', 100_000));
    body.extend(std::iter::repeat_n(b']', 100_000));
    body.push(b'}');
    let (out, _) = feed(&mut ccworld(&dir.0, &["hook"]), body);
    assert_eq!((out.status.code(), out.stdout.len()), (Some(0), 0));
    // The event may be kept without its detail or dropped; a half-written line is neither.
    for line in lines_of(&dir.events().join("sess-d.jsonl")) {
        assert!(ccworld_json::parse(&line).is_ok(), "{line}");
    }
    assert!(names_in(&dir.events()).iter().all(|n| n == "sess-d.jsonl"));
}

#[test]
fn a_state_dir_others_can_write_gets_nothing_and_the_hook_still_exits_0() {
    let dir = TempDir::new("open");
    let state = dir.0.join("open-state");
    fs::create_dir(&state).unwrap();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o777)).unwrap();
    let mut cmd = ccworld(&dir.0, &["hook"]);
    cmd.env("CCWORLD_STATE_DIR", &state);
    let (out, _) = feed(&mut cmd, hook_json("Stop", "s1", "").into_bytes());
    assert_eq!((out.status.code(), out.stdout.len()), (Some(0), 0));
    assert_eq!(names_in(&state), NONE);
}

#[test]
fn a_state_dir_that_is_a_file_is_left_alone_and_the_hook_exits_0() {
    let dir = TempDir::new("file");
    let state = dir.0.join("state-file");
    fs::write(&state, b"keep").unwrap();
    let mut cmd = ccworld(&dir.0, &["hook"]);
    cmd.env("CCWORLD_STATE_DIR", &state);
    let (out, _) = feed(&mut cmd, hook_json("Stop", "s1", "").into_bytes());
    assert_eq!((out.status.code(), out.stdout.len()), (Some(0), 0));
    assert_eq!(fs::read(&state).unwrap(), b"keep");
}

#[test]
fn a_twenty_mib_input_is_drained_whole_and_only_its_header_kept() {
    let dir = TempDir::new("drain");
    let mut body = hook_json("Stop", "sess-big", r#","pad":""#).into_bytes();
    body.truncate(body.len() - 1);
    body.resize(20 << 20, b'a');
    let want = body.len();
    let (out, sent) = feed(&mut ccworld(&dir.0, &["hook"]), body);
    assert_eq!((out.status.code(), out.stdout.len()), (Some(0), 0));
    assert_eq!(sent, want);
    let lines = lines_of(&dir.events().join("sess-big.jsonl"));
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("\"Stop\"") && !lines[0].contains("aaaa"));
}

#[test]
fn a_startup_looks_at_no_more_than_256_entries_per_directory() {
    let dir = TempDir::new("cap");
    let events = dir.events();
    fs::create_dir_all(&events).unwrap();
    for dir in [
        &dir.0.join(".local"),
        &dir.0.join(".local/state"),
        &dir.state(),
        &events,
    ] {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
    }
    fs::create_dir_all(dir.0.join(".claude/sessions")).unwrap();
    for i in 0..300 {
        let path = events.join(format!("old-{i:03}.jsonl"));
        fs::write(&path, b"{}\n").unwrap();
        age(&path, 8);
    }
    let start = hook_json("SessionStart", "sess-new", r#","source":"startup""#);
    let (out, _) = feed(&mut ccworld(&dir.0, &["hook"]), start.into_bytes());
    assert_eq!(out.status.code(), Some(0));
    let old_left = |names: &[String]| names.iter().filter(|n| n.starts_with("old-")).count();
    let left = names_in(&events);
    // Every file is stale, so each of the 256 entries looked at goes, except the new
    // session's own file when the listing reaches it among them.
    let first = old_left(&left);
    assert!(
        (300 - 256..=300 - 255).contains(&first),
        "{first} old files left"
    );
    assert!(left.contains(&"sess-new.jsonl".to_string()));
    // What the first startup left unseen is reached by the next one.
    let next = hook_json("SessionStart", "sess-next", r#","source":"startup""#);
    let (out, _) = feed(&mut ccworld(&dir.0, &["hook"]), next.into_bytes());
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(old_left(&names_in(&events)), 0);
}

#[test]
fn a_resumed_session_start_prunes_nothing_even_when_files_are_months_old() {
    let dir = TempDir::new("resume");
    let events = dir.events();
    fs::create_dir_all(&events).unwrap();
    for dir in [
        &dir.0.join(".local"),
        &dir.0.join(".local/state"),
        &dir.state(),
        &events,
    ] {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let old = events.join("ancient.jsonl");
    fs::write(&old, b"{}\n").unwrap();
    age(&old, 90);
    for source in ["resume", "clear", "compact", "Startup", ""] {
        let extra = format!(r#","source":"{source}""#);
        let start = hook_json("SessionStart", "sess-r", &extra);
        let (out, _) = feed(&mut ccworld(&dir.0, &["hook"]), start.into_bytes());
        assert_eq!(out.status.code(), Some(0));
        assert!(old.exists(), "pruned on source {source:?}");
    }
}

/// The events directory under `dir`'s state, made with every level private.
#[cfg(test)]
fn private_events(dir: &TempDir) -> PathBuf {
    let events = dir.events();
    fs::create_dir_all(&events).unwrap();
    for d in [
        &dir.0.join(".local"),
        &dir.0.join(".local/state"),
        &dir.state(),
        &events,
    ] {
        fs::set_permissions(d, fs::Permissions::from_mode(0o700)).unwrap();
    }
    events
}

/// Writes an event file for `id` in `events`, last changed `days` ago.
#[cfg(test)]
fn old_events(events: &Path, id: &str, days: u64) -> PathBuf {
    let path = events.join(format!("{id}.jsonl"));
    fs::write(&path, b"{}\n").unwrap();
    age(&path, days);
    path
}

#[test]
fn a_startup_keeps_a_live_sessions_files_for_up_to_30_days() {
    let dir = TempDir::new("live");
    let events = private_events(&dir);
    let sessions = dir.0.join(".claude/sessions");
    fs::create_dir_all(&sessions).unwrap();
    for (pid, id) in [(4242, "sess-live"), (4343, "sess-long")] {
        let file = format!(r#"{{"pid":{pid},"sessionId":"{id}","cwd":"/w"}}"#);
        fs::write(sessions.join(format!("{pid}.json")), file).unwrap();
    }
    let live = old_events(&events, "sess-live", 8);
    let long = old_events(&events, "sess-long", 31);
    let gone = old_events(&events, "sess-gone", 8);
    let start = hook_json("SessionStart", "sess-new", r#","source":"startup""#);
    let (out, _) = feed(&mut ccworld(&dir.0, &["hook"]), start.into_bytes());
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        (live.exists(), long.exists(), gone.exists()),
        (true, false, false)
    );
}

#[test]
fn a_startup_deletes_nothing_when_the_sessions_directory_cannot_be_read() {
    let dir = TempDir::new("no-sessions");
    let events = private_events(&dir);
    let old = old_events(&events, "sess-old", 8);
    let start = hook_json("SessionStart", "sess-new", r#","source":"startup""#);
    let (out, _) = feed(&mut ccworld(&dir.0, &["hook"]), start.into_bytes());
    assert_eq!(out.status.code(), Some(0));
    assert!(old.exists());
    assert!(events.join("sess-new.jsonl").exists());
}

#[test]
fn statusline_passes_bytes_that_are_not_utf8_through_unchanged() {
    let dir = TempDir::new("sl-bytes");
    let body: Vec<u8> = (0..=255u8).cycle().take(4096).collect();
    let (out, _) = feed(
        &mut ccworld(&dir.0, &["statusline", "--", "cat"]),
        body.clone(),
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stdout, body);
    assert_eq!(names_in(&dir.state().join("statusline")), NONE);
}

#[test]
fn statusline_runs_the_original_on_a_payload_nested_too_deep_to_parse() {
    let dir = TempDir::new("sl-deep");
    let mut body = br#"{"session_id":"sess-d","x":"#.to_vec();
    body.extend(std::iter::repeat_n(b'{', 50_000));
    let want = body.len();
    let (out, _) = feed(&mut ccworld(&dir.0, &["statusline", "--", "wc -c"]), body);
    assert_eq!(out.status.code(), Some(0));
    let counted: usize = String::from_utf8(out.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert_eq!(counted, want);
    assert_eq!(names_in(&dir.state().join("statusline")), NONE);
}

#[test]
fn statusline_passes_every_exit_code_through() {
    let dir = TempDir::new("sl-codes");
    for code in 0..=255 {
        let cmd = format!("printf 'c{code}'; exit {code}");
        let (out, _) = feed(
            &mut ccworld(&dir.0, &["statusline", "--", &cmd]),
            b"{}".to_vec(),
        );
        assert_eq!(out.status.code(), Some(code), "{code}");
        assert_eq!(out.stdout, format!("c{code}").as_bytes());
    }
}

#[test]
fn statusline_output_larger_than_a_pipe_while_input_is_unread_does_not_hang() {
    let dir = TempDir::new("sl-pipe");
    let mut body = br#"{"session_id":"sess-p","pad":""#.to_vec();
    body.resize(512 << 10, b'c');
    body.extend_from_slice(b"\"}");
    let original = "head -c 300000 /dev/zero | tr '\\0' z";
    let (out, _) = feed(&mut ccworld(&dir.0, &["statusline", "--", original]), body);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stdout.len(), 300_000);
    assert!(out.stdout.iter().all(|b| *b == b'z'));
}

#[test]
fn statusline_with_a_broken_state_dir_still_runs_the_original() {
    let dir = TempDir::new("sl-broken");
    let state = dir.0.join("not-a-dir");
    fs::write(&state, b"x").unwrap();
    let body = br#"{"session_id":"sess-b","rate_limits":{}}"#.to_vec();
    let mut cmd = ccworld(&dir.0, &["statusline", "--", "printf ok; cat >/dev/null"]);
    cmd.env("CCWORLD_STATE_DIR", &state);
    let (out, _) = feed(&mut cmd, body);
    assert_eq!(
        (out.status.code(), out.stdout.as_slice()),
        (Some(0), &b"ok"[..])
    );
    assert_eq!(fs::read(&state).unwrap(), b"x");
}

#[test]
fn statusline_without_an_original_prints_nothing_even_for_garbage() {
    let dir = TempDir::new("sl-none");
    for body in [
        &b""[..],
        b"\xff\xfe",
        b"{",
        b"[]",
        b"{\"session_id\":\"../x\"}",
    ] {
        let (out, _) = feed(&mut ccworld(&dir.0, &["statusline"]), body.to_vec());
        assert_eq!(
            (out.status.code(), out.stdout.len()),
            (Some(0), 0),
            "{body:?}"
        );
    }
    assert!(!dir.0.join("x").exists() && !dir.state().join("x").exists());
}

#[test]
fn twenty_concurrent_statuslines_leave_one_whole_snapshot_and_no_temp() {
    let dir = TempDir::new("sl-race");
    let body = |pct: u32| {
        format!(
            r#"{{"session_id":"sess-c","rate_limits":{{"five_hour":{{"used_percentage":{pct},"resets_at":1900000000}}}}}}"#
        )
    };
    let children: Vec<_> = (0..20)
        .map(|i| {
            let mut child = ccworld(&dir.0, &["statusline"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(body(i).as_bytes())
                .unwrap();
            child
        })
        .collect();
    for child in children {
        let out = child.wait_with_output().unwrap();
        assert_eq!((out.status.code(), out.stdout.len()), (Some(0), 0));
    }
    let snaps = dir.state().join("statusline");
    assert_eq!(names_in(&snaps), ["sess-c.json"]);
    let text = fs::read_to_string(snaps.join("sess-c.json")).unwrap();
    let snap = ccworld::statusline::decode_snapshot(&text).expect(&text);
    let pct = snap.usage.five_hour.unwrap().used_pct;
    assert!(pct < 20, "{text}");
}
