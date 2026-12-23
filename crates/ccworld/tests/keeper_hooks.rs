//! Runs the keeper's hooks as Claude Code would: the generated commands, through a shell, on
//! the built binary, over a hand-written home directory.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use ccworld::claude::settings_gen::run_record::{prepare, quit};
use ccworld::keeper_launch::commands;
use ccworld::procs::probe_starts;

const SEND: &str = r#"{"tool_name":"SendMessage","tool_input":{"to":"skiff","message":"hello"},"tool_response":{"success":true,"msg_id":"m-1"}}"#;

const ALLOW: &str = concat!(
    r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#,
    "\n"
);

/// A scratch home directory, removed on drop (`testutil` is not reachable from `tests/`).
struct Home(PathBuf);

impl Home {
    fn new(tag: &str) -> std::io::Result<Home> {
        let dir = std::env::temp_dir().join(format!("ccw-keeper-{tag}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        // A repository of its own, so no repository around the temporary directory is read.
        fs::create_dir_all(dir.join("the keeper's/.git"))?;
        fs::create_dir_all(dir.join(".claude/sessions"))?;
        Ok(Home(dir))
    }

    fn keeper(&self) -> PathBuf {
        self.0.join("the keeper's")
    }

    /// Runs `command` through a shell with `input` on standard input, with only HOME, PATH
    /// and the coverage variables set.
    fn shell(&self, command: &str, input: &str) -> std::io::Result<Output> {
        let mut cmd = Command::new("/bin/sh");
        cmd.env_clear()
            .args(["-c", command])
            .env("HOME", &self.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in std::env::vars() {
            let coverage = key == "LLVM_PROFILE_FILE" || key.starts_with("CARGO_LLVM_COV");
            if key == "PATH" || coverage {
                cmd.env(key, value);
            }
        }
        let mut child = cmd.spawn()?;
        // Dropped at the end of the statement, which closes the child's standard input.
        child
            .stdin
            .take()
            .map_or(Ok(()), |mut pipe| pipe.write_all(input.as_bytes()))?;
        child.wait_with_output()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn exe() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_ccworld"))
}

/// The output of a hook that exited 0 and said nothing on standard error.
fn quiet(out: &Output) -> String {
    assert_eq!(out.status.code(), Some(0), "{:?}", out.stderr);
    assert_eq!(out.stderr, b"");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn approval_hook_command_allows_a_saved_approval_and_nothing_else() {
    let home = Home::new("approval").unwrap();
    let hooks = commands(exe(), &home.keeper()).unwrap();
    let ask = |input: &str| quiet(&home.shell(&hooks.approval, input).unwrap());
    assert_eq!(ask(SEND), "", "no run record yet");

    // This process stands for the running ccworld.
    let state = home.0.join(".local/state/ccworld");
    ccworld::sys::ensure_private_dir(&state, owner(&home.0)).unwrap();
    let now_ms = u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap();
    let proc_exists = Path::new("/proc/stat").is_file();
    // The real time, whatever `prepare` is told: `ps` gives ages, so a start time is only right
    // against the clock they were read by.
    let probe = |pids: &[u32], _| {
        let ps = Path::new("/bin/ps");
        probe_starts(pids, now_ms / 1000, proc_exists, Some(ps))
    };
    // Written as if a minute ago, so the rule saved below is newer.
    let made = prepare(
        &state,
        std::process::id(),
        &[home.keeper()],
        now_ms - 60_000,
        &probe,
    );
    assert!(made.record.is_some());
    assert_eq!(ask(SEND), "", "no rule yet");

    fs::create_dir_all(home.keeper().join(".claude")).unwrap();
    fs::write(
        home.keeper().join(".claude/settings.local.json"),
        r#"{"permissions":{"allow":["SendMessage"]}}"#,
    )
    .unwrap();
    assert_eq!(ask(SEND), ALLOW);
    assert_eq!(ask(&SEND.replace("SendMessage", "Bash")), "");
}

fn owner(path: &Path) -> u32 {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(path).map_or(u32::MAX, |meta| meta.uid())
}

/// A repository with a subdirectory, and a linked worktree of it, written by hand.
fn repository_with_worktree(top: &Path) -> std::io::Result<()> {
    let link = top.join("main/.git/worktrees/wt");
    fs::create_dir_all(&link)?;
    fs::create_dir_all(top.join("main/sub"))?;
    fs::create_dir_all(top.join("wt/sub"))?;
    fs::write(link.join("commondir"), "../..\n")?;
    let back = format!("{}\n", top.join("wt/.git").display());
    fs::write(link.join("gitdir"), back)?;
    let forth = format!("gitdir: {}\n", link.display());
    fs::write(top.join("wt/.git"), forth)
}

/// Records this process as the running ccworld, as of a minute ago, so that a rule saved
/// afterwards is newer than the record.
fn start_ccworld(state: &Path, keeper: &Path) {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let now_ms = u64::try_from(since_epoch.as_millis()).unwrap_or_default();
    let proc_exists = Path::new("/proc/stat").is_file();
    let probe = |pids: &[u32], _| {
        let ps = Path::new("/bin/ps");
        probe_starts(pids, now_ms / 1000, proc_exists, Some(ps))
    };
    let keepers = [keeper.to_path_buf()];
    let made = prepare(state, std::process::id(), &keepers, now_ms - 60_000, &probe);
    assert!(made.record.is_some());
}

#[test]
fn a_saved_approval_ends_with_ccworld_in_a_repository_and_a_linked_worktree() {
    for started_in in ["main/sub", "wt", "wt/sub"] {
        let home = Home::new(&format!("gate-{}", started_in.replace('/', "-"))).unwrap();
        let top = fs::canonicalize(&home.0).unwrap();
        repository_with_worktree(&top).unwrap();
        let keeper = top.join(started_in);
        let hooks = commands(exe(), &keeper).unwrap();
        let ask = || quiet(&home.shell(&hooks.approval, SEND).unwrap());
        // Claude Code saves at the main repository's root, wherever the keeper started.
        let rule = top.join("main/.claude/settings.local.json");
        let dont_ask_again = || {
            fs::create_dir_all(top.join("main/.claude")).unwrap();
            fs::write(&rule, r#"{"permissions":{"allow":["SendMessage"]}}"#).unwrap();
        };
        let held = || fs::read_to_string(&rule).unwrap().contains("SendMessage");
        let state = home.0.join(".local/state/ccworld");
        ccworld::sys::ensure_private_dir(&state, owner(&home.0)).unwrap();

        start_ccworld(&state, &keeper);
        assert_eq!(ask(), "", "{started_in}: no rule yet");
        dont_ask_again();
        assert_eq!(ask(), ALLOW, "{started_in}");

        quit(&state, std::process::id(), &[]);
        assert!(!held(), "{started_in}: quitting takes the rule out");
        dont_ask_again();
        assert_eq!(ask(), "", "{started_in}: saved while ccworld is down");

        start_ccworld(&state, &keeper);
        assert!(!held(), "{started_in}: starting takes the rule out");
        assert_eq!(ask(), "", "{started_in}: after a restart");
        dont_ask_again();
        assert_eq!(ask(), ALLOW, "{started_in}: chosen again");
    }
}

#[test]
fn status_hook_command_writes_the_usage_summary_for_the_built_in_keeper_only() {
    let home = Home::new("usage").unwrap();
    let builtin = home.0.join(".config/ccworld/keeper");
    ccworld::sys::ensure_private_dir(&builtin, owner(&home.0)).unwrap();
    let run = |directory: &Path| {
        let hooks = commands(exe(), directory).unwrap();
        quiet(&home.shell(&hooks.status, r#"{"prompt":"hello"}"#).unwrap())
    };
    // The built-in directory exists, but this keeper runs in a directory of its own.
    let said = run(&home.keeper());
    assert!(!said.contains("usage.md"), "{said}");
    assert!(!builtin.join("usage.md").exists());
    let said = run(&builtin);
    assert!(said.contains("usage.md"), "{said}");
    let written = fs::read_to_string(builtin.join("usage.md")).unwrap();
    assert!(
        written.contains("No token usage has been recorded"),
        "{written}"
    );
}

#[test]
fn send_hook_command_records_the_id_and_ref_of_a_full_result() {
    // The members Claude Code 2.1.339 gives a result, with values written by hand
    // (docs/decisions/0037).
    let sent = r#"{"hook_event_name":"PostToolUse","tool_name":"SendMessage","tool_input":{"to":"skiff [0a1b2c]","message":"hello"},"tool_response":{"success":true,"message":"in the inbox","display":"sent","msg_id":"00000000-0000-4000-8000-000000000001"}}"#;
    let shared_name = r#"{"hook_event_name":"PostToolUse","tool_name":"SendMessage","tool_input":{"to":"skiff","message":"hello"},"tool_response":{"success":false,"message":"2 agents are named 'skiff'","display":"Not sent"}}"#;
    let home = Home::new("full").unwrap();
    let hooks = commands(exe(), &home.keeper()).unwrap();
    for payload in [shared_name, sent] {
        assert_eq!(quiet(&home.shell(&hooks.send_record, payload).unwrap()), "");
    }
    let ledger = home.0.join(".local/state/ccworld/keeper-sent.jsonl");
    let lines = fs::read_to_string(ledger).unwrap();
    let id = "00000000-0000-4000-8000-000000000001";
    let want = format!(r#"{{"target":"skiff","ref":"0a1b2c","msg_id":"{id}","time":"#);
    assert!(lines.starts_with(&want), "{lines}");
    assert_eq!(lines.lines().count(), 1, "{lines}");
}

#[test]
fn status_hook_command_prints_the_sessions_as_context() {
    let home = Home::new("status").unwrap();
    let pid = std::process::id();
    let session = format!(
        r#"{{"pid":{pid},"sessionId":"fixture-1","cwd":"/work/boat","name":"skiff","status":"busy"}}"#
    );
    fs::write(home.0.join(format!(".claude/sessions/{pid}.json")), session).unwrap();
    let hooks = commands(exe(), &home.keeper()).unwrap();
    let out = quiet(&home.shell(&hooks.status, r#"{"prompt":"hello"}"#).unwrap());
    let root = ccworld_json::parse(&out).unwrap();
    let context = root
        .get("hookSpecificOutput")
        .and_then(|o| o.get("additionalContext"))
        .and_then(ccworld_json::Value::as_str)
        .unwrap();
    assert_eq!(
        context,
        r#"{"sessions":[{"id":"fixture-1","name":"skiff","folder":"boat","state":"working","since_s":0}],"truncated":false}"#
    );
}

#[test]
fn send_hook_command_records_the_target_and_prints_nothing() {
    let home = Home::new("sent").unwrap();
    let hooks = commands(exe(), &home.keeper()).unwrap();
    assert_eq!(quiet(&home.shell(&hooks.send_record, SEND).unwrap()), "");
    let ledger = home.0.join(".local/state/ccworld/keeper-sent.jsonl");
    let line = fs::read_to_string(ledger).unwrap();
    let want = r#"{"target":"skiff","msg_id":"m-1","time":"#;
    assert!(line.starts_with(want), "{line}");
}

#[test]
fn keeper_hook_with_unknown_arguments_or_no_home_exits_0_silently() {
    let home = Home::new("unknown").unwrap();
    let ccworld = format!("'{}' keeper-hook", exe().display());
    for args in ["", " approval", " bogus", " status a b"] {
        let out = home.shell(&format!("{ccworld}{args}"), SEND).unwrap();
        assert_eq!(quiet(&out), "", "{args}");
    }
    let out = home.shell(&format!("unset HOME; {ccworld} status"), SEND);
    assert_eq!(quiet(&out.unwrap()), "");
}
