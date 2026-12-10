//! Tests for the keeper's hooks over a temporary state directory and a keeper directory that
//! is a repository of its own, with a process table the test builds.

use super::*;
use crate::claude::settings_gen::run_record::prepare;
use crate::events::ledger::LEDGER;
use crate::hook::{HookDirs, run_hook};
use crate::procs::START_SLACK_S;
use crate::testutil::TempDir;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

const NOW: u64 = 9_000_000;
/// When the run record is written; a rule saved after it counts.
const RECORDED: u64 = 1_000_000;
const PID: u32 = 11;
const START: u64 = 100;
const ALLOWED: &str = r#"{"permissions":{"allow":["SendMessage"]}}"#;
const SEND: &str = r#"{"session_id":"k1","hook_event_name":"PermissionRequest","tool_name":"SendMessage","tool_input":{"to":"skiff","message":"raise the anchor"}}"#;

/// A process table where `PID` started at `start`, or holds nothing.
fn table(start: Option<u64>) -> impl Fn(&[u32], u64) -> Option<BTreeMap<u32, u64>> {
    move |_, _| Some(start.map(|s| (PID, s)).into_iter().collect())
}

struct World {
    dir: TempDir,
    state: PathBuf,
    keeper: PathBuf,
    uid: u32,
}

impl World {
    fn new() -> World {
        let dir = TempDir::new("keeper-hook");
        let keeper = dir.path().join("keeper");
        // A repository of its own, so no repository around the temporary directory is read.
        fs::create_dir_all(keeper.join(".git")).unwrap();
        World {
            state: dir.path().join("state"),
            uid: fs::metadata(dir.path()).unwrap().uid(),
            keeper,
            dir,
        }
    }

    /// A world where every condition of the approval holds.
    fn approved() -> World {
        let w = World::new();
        w.record();
        w.rule(ALLOWED, RECORDED + 1);
        w
    }

    /// Writes the run record, which clears the keeper's rule file.
    fn record(&self) {
        ensure_private_dir(&self.state, self.uid).unwrap();
        let keeper = std::slice::from_ref(&self.keeper);
        let made = prepare(&self.state, PID, keeper, RECORDED, &table(Some(START)));
        assert!(made.record.is_some());
    }

    /// Writes the rule file as last modified at `ms`.
    fn rule(&self, text: &str, ms: u64) {
        let path = self.dir.write("keeper/.claude/settings.local.json", text);
        let file = File::options().write(true).open(path).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_millis(ms))
            .unwrap();
    }

    fn ask(&self, payload: &str, start: Option<u64>) -> Option<&'static str> {
        approval(
            &mut payload.as_bytes(),
            &self.state,
            self.uid,
            &self.keeper,
            NOW,
            &table(start),
        )
    }

    fn send(&self, payload: &str, now_ms: u64) {
        record_send(&mut payload.as_bytes(), &self.state, self.uid, now_ms);
    }

    fn ledger(&self) -> Option<String> {
        fs::read_to_string(self.state.join(LEDGER)).ok()
    }
}

#[test]
fn approval_hook_allows_when_every_condition_holds() {
    let w = World::approved();
    assert_eq!(
        w.ask(SEND, Some(START)),
        Some(
            r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#
        )
    );
}

#[test]
fn approval_hook_is_silent_for_another_tool_and_for_bad_input() {
    let w = World::approved();
    let other = SEND.replace("SendMessage", "Bash");
    for payload in [other.as_str(), "", "{", "[]", SEND.trim_end_matches('}')] {
        assert_eq!(w.ask(payload, Some(START)), None, "{payload}");
    }
    let mut not_text: &[u8] = b"\xff\xfe";
    let table = table(Some(START));
    let got = approval(&mut not_text, &w.state, w.uid, &w.keeper, NOW, &table);
    assert_eq!(got, None);
}

#[test]
fn approval_hook_is_silent_without_the_rule_or_its_file() {
    let w = World::new();
    w.record();
    assert_eq!(w.ask(SEND, Some(START)), None, "missing file");
    w.rule(r#"{"permissions":{"allow":["Bash"]}}"#, RECORDED + 1);
    assert_eq!(w.ask(SEND, Some(START)), None, "no rule");
    w.rule("{not json", RECORDED + 1);
    assert_eq!(w.ask(SEND, Some(START)), None, "bad JSON");
    w.rule(ALLOWED, RECORDED + 1);
    assert_eq!(w.ask(SEND, Some(START)), Some(ALLOW));
}

#[test]
fn approval_hook_is_silent_without_a_live_run_record() {
    let w = World::new();
    ensure_private_dir(&w.state, w.uid).unwrap();
    w.rule(ALLOWED, RECORDED + 1);
    assert_eq!(w.ask(SEND, Some(START)), None, "no run record");

    let w = World::approved();
    assert_eq!(w.ask(SEND, None), None, "dead process");
    let reused = START + START_SLACK_S + 1;
    assert_eq!(w.ask(SEND, Some(reused)), None, "reused process id");
    fs::write(w.state.join("keeper-run.json"), "{").unwrap();
    assert_eq!(w.ask(SEND, Some(START)), None, "damaged record");
}

#[test]
fn approval_hook_is_silent_for_a_rule_older_than_the_record() {
    let w = World::approved();
    w.rule(ALLOWED, RECORDED - 1);
    assert_eq!(w.ask(SEND, Some(START)), None);
}

#[test]
fn approval_hook_is_silent_in_an_open_state_directory_or_a_relative_one() {
    let w = World::approved();
    let relative = approval(
        &mut SEND.as_bytes(),
        &w.state,
        w.uid,
        Path::new("keeper"),
        NOW,
        &table(Some(START)),
    );
    assert_eq!(relative, None);
    fs::set_permissions(&w.state, fs::Permissions::from_mode(0o777)).unwrap();
    assert_eq!(w.ask(SEND, Some(START)), None);
}

#[test]
fn a_hook_payload_at_the_limit_is_read_and_one_over_it_is_not() {
    let w = World::approved();
    let table = table(Some(START));
    let ask = |extra: u64| {
        let padded = io::repeat(b' ').take(MAX_INPUT - SEND.len() as u64 + extra);
        let mut stdin = SEND.as_bytes().chain(padded);
        approval(&mut stdin, &w.state, w.uid, &w.keeper, NOW, &table)
    };
    assert_eq!(ask(0), Some(ALLOW));
    assert_eq!(ask(1), None);
}

#[test]
fn status_hook_gives_the_status_line_as_context() {
    let w = World::new();
    let paths = Paths {
        home: w.dir.path().to_path_buf(),
        claude_dir: w.dir.path().join(".claude"),
        state_dir: w.state.clone(),
        config_dir: w.dir.path().join("config"),
    };
    let utc = |_: &[&str]| Some("+0000".to_owned());
    let none = |w: &World| {
        status(
            &mut io::empty(),
            &paths,
            w.uid,
            None,
            Box::new(table(None)),
            NOW,
            &utc,
        )
    };
    assert_eq!(
        none(&w),
        r#"{"hookSpecificOutput":{"hookEventName":"UserPromptSubmit","additionalContext":"{\"sessions\":[],\"truncated\":false}"}}"#
    );
    // A file where the session directory should be cannot be listed.
    w.dir.write(".claude/sessions", "");
    let said = none(&w);
    assert!(
        said.contains(r#""additionalContext":"ccworld status is unavailable: cannot list"#),
        "{said}"
    );
}

#[test]
fn send_hook_appends_one_ledger_line_without_text() {
    let w = World::new();
    let first = r#"{"tool_name":"SendMessage","tool_input":{"to":"skiff","message":"raise the anchor"},"tool_response":{"success":true,"msg_id":"m-1"}}"#;
    w.send(first, 5);
    let second = r#"{"tool_name":"SendMessage","tool_input":{"to":"a \"dory\""}}"#;
    w.send(second, 6);
    w.send(r#"{"tool_name":"Bash","tool_input":{"to":"x"}}"#, 7);
    w.send("not json", 8);
    assert_eq!(
        w.ledger().unwrap(),
        "{\"target\":\"skiff\",\"msg_id\":\"m-1\",\"time\":5}\n\
         {\"target\":\"a \\\"dory\\\"\",\"msg_id\":null,\"time\":6}\n"
    );
    let mode = fs::metadata(w.state.join(LEDGER)).unwrap().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn send_hook_records_a_target_given_with_a_ref_under_its_name_and_the_ref_apart() {
    let w = World::new();
    for (to, time) in [("skiff [r7]", 5), ("skiff", 6), ("skiff [two words]", 7)] {
        let payload = format!(r#"{{"tool_name":"SendMessage","tool_input":{{"to":"{to}"}}}}"#);
        w.send(&payload, time);
    }
    assert_eq!(
        w.ledger().unwrap(),
        "{\"target\":\"skiff\",\"ref\":\"r7\",\"msg_id\":null,\"time\":5}\n\
         {\"target\":\"skiff\",\"msg_id\":null,\"time\":6}\n\
         {\"target\":\"skiff [two words]\",\"msg_id\":null,\"time\":7}\n"
    );
}

#[test]
fn send_hook_rotates_a_full_ledger() {
    let w = World::new();
    ensure_private_dir(&w.state, w.uid).unwrap();
    let full = File::create(w.state.join(LEDGER)).unwrap();
    full.set_len(crate::events::ROTATE_AT + 1).unwrap();
    w.send(
        r#"{"tool_name":"SendMessage","tool_input":{"to":"skiff"}}"#,
        5,
    );
    assert_eq!(
        w.ledger().unwrap(),
        "{\"target\":\"skiff\",\"msg_id\":null,\"time\":5}\n"
    );
    let old = fs::metadata(w.state.join(format!("{LEDGER}.1"))).unwrap();
    assert_eq!(old.len(), crate::events::ROTATE_AT + 1);
}

/// Every file under `dir`.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files(&path));
        } else {
            found.push(path);
        }
    }
    found
}

#[test]
fn no_file_a_hook_writes_holds_the_text_of_a_peer_message() {
    let w = World::approved();
    let (events, statusline) = (w.state.join("events"), w.state.join("statusline"));
    let sessions = w.dir.path().join("sessions");
    let dirs = HookDirs {
        events: &events,
        statusline: &statusline,
        sessions: &sessions,
        uid: w.uid,
    };
    let peer = r#"{"session_id":"s1","hook_event_name":"UserPromptSubmit","prompt":"<cross-session-message from-name=\"keeper\" from-mode=\"prompting\">\nraise the anchor\n</cross-session-message>"}"#;
    run_hook(&mut peer.as_bytes(), &dirs, NOW);
    let sent = SEND.replace("PermissionRequest", "PostToolUse");
    run_hook(&mut sent.as_bytes(), &dirs, NOW);
    assert_eq!(w.ask(SEND, Some(START)), Some(ALLOW));
    w.send(&sent, NOW);
    let all = files(&w.state);
    let text: String = all
        .iter()
        .map(|file| fs::read_to_string(file).unwrap())
        .collect();
    // The files were written, so the search below looks at something.
    assert!(text.contains(r#""detail":"keeper""#), "{text}");
    assert!(text.contains(r#""target":"skiff""#), "{text}");
    assert!(!text.contains("anchor"), "{text}");
}

#[test]
fn hook_commands_quote_the_program_and_the_directory() {
    let got = commands(Path::new("/opt/a b/ccworld"), Path::new("/work/it's")).unwrap();
    assert_eq!(
        got,
        HookCommands {
            approval: r"'/opt/a b/ccworld' keeper-hook approval '/work/it'\''s'".to_string(),
            status: r"'/opt/a b/ccworld' keeper-hook status '/work/it'\''s'".to_string(),
            send_record: "'/opt/a b/ccworld' keeper-hook sent".to_string(),
        }
    );
    assert!(commands(Path::new(""), Path::new("/work")).is_err());
    let reason = commands(Path::new("/ccworld"), Path::new("work")).unwrap_err();
    assert!(reason.contains("absolute"), "{reason}");
}
