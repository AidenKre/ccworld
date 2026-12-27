//! Tests for `status`: what each session is called, how the object fits its ceiling, and what a
//! read of a hand-written directory gives.

use super::*;
use crate::model::types::BlockReason;
use crate::testutil::TempDir;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

const NOW: u64 = 1_000_000_000;

fn file(status: Option<SessionStatus>) -> SessionFile {
    SessionFile {
        pid: 7,
        session_id: "s".to_string(),
        cwd: PathBuf::from("/work/boat"),
        name: Some("skiff".to_string()),
        name_source: None,
        status,
        started_at_ms: Some(100),
        status_updated_at_ms: Some(200),
    }
}

fn session(activity: Activity) -> Session {
    Session {
        id: "s".to_string(),
        pid: 7,
        cwd: PathBuf::from("/work/boat"),
        name: "fleet name".to_string(),
        activity,
        model: None,
        branch: None,
        context: None,
        tokens_per_min: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: Some("question text".to_string()),
        usage_share_pct: None,
        hooks_seen: false,
        compaction: None,
        cache: None,
        sign_ms: None,
    }
}

fn state(activity: Activity) -> State {
    state_of(&session(activity), &file(Some(SessionStatus::Idle)))
}

#[test]
fn a_working_session_is_working() {
    assert_eq!(state(Activity::Working), State::Working);
    assert_eq!(State::Working.word(), "working");
}

#[test]
fn a_blocked_session_is_waiting() {
    let blocked = Activity::Blocked {
        reason: BlockReason::Question,
        since_ms: 1,
    };
    assert_eq!(state(blocked), State::Waiting);
    assert_eq!(State::Waiting.word(), "waiting");
}

#[test]
fn done_and_resting_sessions_are_idle() {
    assert_eq!(state(Activity::Done { since_ms: 1 }), State::Idle);
    assert_eq!(state(Activity::Anchored { since_ms: 1 }), State::Idle);
    let limited = Activity::Limited {
        resets_at_s: 9,
        since_ms: 1,
    };
    assert_eq!(state(limited), State::Idle);
    assert_eq!(State::Idle.word(), "idle");
}

#[test]
fn a_session_ccworld_cannot_classify_is_unknown() {
    let error = Activity::Error {
        message: "x".to_string(),
        since_ms: 1,
    };
    assert_eq!(state(error), State::Unknown);
    assert_eq!(State::Unknown.word(), "unknown");
    // Nothing has said what it is doing: no hook, and no status ccworld reads.
    let rest = session(Activity::Anchored { since_ms: 1 });
    assert_eq!(state_of(&rest, &file(None)), State::Unknown);
    let other = file(Some(SessionStatus::Other));
    assert_eq!(state_of(&rest, &other), State::Unknown);
    let mut hooked = rest.clone();
    hooked.hooks_seen = true;
    assert_eq!(state_of(&hooked, &other), State::Idle);
    let done = session(Activity::Done { since_ms: 1 });
    assert_eq!(state_of(&done, &file(None)), State::Idle);
}

#[test]
fn the_time_of_change_is_the_states_own_unless_the_read_stamped_it() {
    let at = |s: &Session, f: &SessionFile| changed_ms(s, f, NOW);
    let idle = file(Some(SessionStatus::Idle));
    assert_eq!(at(&session(Activity::Done { since_ms: 300 }), &idle), 300);
    let stamped = session(Activity::Anchored { since_ms: NOW });
    assert_eq!(at(&stamped, &idle), 200);
    let mut turn = session(Activity::Working);
    turn.turn_started_ms = Some(400);
    assert_eq!(at(&turn, &idle), 400);
    turn.turn_started_ms = None;
    assert_eq!(at(&turn, &idle), 200);
    let mut bare = file(None);
    bare.status_updated_at_ms = None;
    assert_eq!(at(&stamped, &bare), 100);
    bare.started_at_ms = None;
    assert_eq!(at(&stamped, &bare), NOW);
}

#[test]
fn an_entry_takes_claude_codes_name_and_the_folders_last_part() {
    let working = session(Activity::Working);
    let got = entry(&working, &file(None), NOW);
    assert_eq!((got.name.as_str(), got.folder.as_str()), ("skiff", "boat"));
    let mut nameless = file(None);
    nameless.name = None;
    let mut rootless = working.clone();
    rootless.cwd = PathBuf::from("/");
    let got = entry(&rootless, &nameless, NOW);
    assert_eq!((got.name.as_str(), got.folder.as_str()), ("", ""));
}

fn made(id: &str, state: State, changed_ms: u64) -> Entry {
    Entry {
        id: id.to_string(),
        name: "n".repeat(MAX_LABEL),
        folder: "f".to_string(),
        state,
        changed_ms,
        keeper: false,
    }
}

fn parsed(line: &str) -> Value {
    ccworld_json::parse(line).unwrap()
}

/// The member `key` of every session in `line`, as text.
fn column(line: &str, key: &str) -> Vec<String> {
    parsed(line)
        .get("sessions")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .map(|s| match s.get(key).unwrap() {
            Value::String(text) | Value::Number(text) => text.clone(),
            other => panic!("{other:?}"),
        })
        .collect()
}

fn truncated(line: &str) -> bool {
    parsed(line)
        .get("truncated")
        .and_then(Value::as_bool)
        .unwrap()
}

#[test]
fn the_object_has_exactly_the_contracts_fields_newest_change_first() {
    let entries = vec![
        made("c", State::Idle, 1_000),
        made("b", State::Working, 5_000),
        made("a", State::Waiting, 1_000),
    ];
    let line = render(entries, 9_999);
    let name = "n".repeat(MAX_LABEL);
    let one = |id: &str, state: &str, since: u64| {
        format!(
            r#"{{"id":"{id}","name":"{name}","folder":"f","state":"{state}","since_s":{since}}}"#
        )
    };
    let want = format!(
        r#"{{"sessions":[{},{},{}],"truncated":false}}"#,
        one("b", "working", 4),
        one("a", "waiting", 8),
        one("c", "idle", 8),
    );
    assert_eq!(line, want);
    assert_eq!(
        render(Vec::new(), 0),
        r#"{"sessions":[],"truncated":false}"#
    );
}

#[test]
fn a_change_ahead_of_the_clock_is_zero_seconds_old() {
    let line = render(vec![made("a", State::Idle, 5_000)], 1_000);
    assert_eq!(column(&line, "since_s"), ["0"]);
}

/// Idle entries whose object is exactly `chars` characters long.
fn filling(chars: usize) -> Vec<Entry> {
    let mut entries: Vec<Entry> = (0..50)
        .map(|i| made(&format!("id{i:02}"), State::Idle, 0))
        .collect();
    let spare = chars - object(&entries, false, 0).chars().count();
    // A character of two bytes: the ceiling counts characters.
    entries[0].folder.push_str(&"é".repeat(spare));
    entries
}

#[test]
fn the_printed_line_may_reach_the_ceiling_but_not_pass_it() {
    let fits = render(filling(MAX_STATUS_CHARS - 1), 0);
    assert_eq!(fits.chars().count(), MAX_STATUS_CHARS - 1);
    assert!(!truncated(&fits));
    assert_eq!(column(&fits, "id").len(), 50);
    let over = render(filling(MAX_STATUS_CHARS), 0);
    assert!(over.chars().count() < MAX_STATUS_CHARS);
    assert!(truncated(&over));
    assert_eq!(column(&over, "id").len(), 49);
}

#[test]
fn too_many_sessions_lose_the_longest_idle_ones_first() {
    // The two oldest are not idle, so they must outlast every idle session left out.
    let mut entries = vec![
        made("work", State::Working, 1),
        made("wait", State::Waiting, 2),
    ];
    entries.extend((0..100).map(|i| made(&format!("idle{i:03}"), State::Idle, 100 + i)));
    let line = render(entries, 10_000);
    assert!(truncated(&line));
    assert!(line.chars().count() < MAX_STATUS_CHARS);
    let ids = column(&line, "id");
    let idle = ids.len() - 2;
    let mut want: Vec<String> = (100 - idle..100)
        .rev()
        .map(|i| format!("idle{i:03}"))
        .collect();
    want.extend(["wait".to_string(), "work".to_string()]);
    assert_eq!(ids, want);
    // No more were left out than the ceiling asked.
    let one_entry = line.chars().count() / ids.len();
    assert!(line.chars().count() + one_entry >= MAX_STATUS_CHARS);
}

#[test]
fn truncation_with_no_idle_session_left_drops_the_oldest_of_the_rest() {
    let mut entries: Vec<Entry> = (0..100)
        .map(|i| made(&format!("w{i:03}"), State::Working, 100 + i))
        .collect();
    entries.push(made("idle", State::Idle, 10_000));
    let line = render(entries, 10_000);
    assert!(truncated(&line));
    let ids = column(&line, "id");
    let want: Vec<String> = (100 - ids.len()..100)
        .rev()
        .map(|i| format!("w{i:03}"))
        .collect();
    assert_eq!(ids, want);
}

/// A home directory holding hand-written session files.
struct Home {
    dir: TempDir,
    uid: u32,
}

impl Home {
    fn new() -> Home {
        let dir = TempDir::new("status");
        let uid = fs::metadata(dir.path()).unwrap().uid();
        Home { dir, uid }
    }

    fn paths(&self) -> Paths {
        let home = self.dir.path().to_str().unwrap().to_string();
        Paths::from_env(&BTreeMap::from([("HOME".to_string(), home)])).unwrap()
    }

    /// Writes the session file of `pid`; `rest` is more members, each after its comma.
    fn session(&self, pid: u32, id: &str, rest: &str) {
        self.dir.write(
            &format!(".claude/sessions/{pid}.json"),
            &format!(r#"{{"pid":{pid},"sessionId":"{id}","cwd":"/work/{id}-dir"{rest}}}"#),
        );
    }

    fn report(&self) -> Result<String, String> {
        report(&self.paths(), self.uid, probe(), NOW)
    }
}

/// Every pid below 100 exists; the others do not.
fn probe() -> Probe {
    Box::new(|pids, _| Some(pids.iter().filter(|p| **p < 100).map(|p| (*p, 0)).collect()))
}

#[test]
fn an_empty_or_missing_session_directory_is_an_empty_list() {
    let home = Home::new();
    let empty = r#"{"sessions":[],"truncated":false}"#;
    assert_eq!(home.report().unwrap(), empty);
    fs::create_dir_all(home.paths().sessions_dir()).unwrap();
    assert_eq!(home.report().unwrap(), empty);
    assert!(
        !home.paths().state_dir.exists(),
        "a status read makes nothing"
    );
}

#[test]
fn a_read_lists_the_live_sessions_with_their_state_and_age() {
    let home = Home::new();
    let rest = r#","status":"idle","statusUpdatedAt":400000000"#;
    home.session(1, "rest", rest);
    home.session(2, "busy", r#","status":"busy","statusUpdatedAt":999990000"#);
    let asks = r#","status":"waiting","statusUpdatedAt":999000000"#;
    home.session(3, "asks", asks);
    home.session(200, "gone", r#","status":"busy""#);
    let line = home.report().unwrap();
    assert_eq!(column(&line, "id"), ["busy", "asks", "rest"]);
    assert_eq!(column(&line, "state"), ["working", "waiting", "idle"]);
    assert_eq!(column(&line, "since_s"), ["10", "1000", "600000"]);
    let folders = ["busy-dir", "asks-dir", "rest-dir"];
    assert_eq!(column(&line, "folder"), folders);
}

#[test]
fn hostile_names_stay_valid_json_and_clipped() {
    let home = Home::new();
    // Quotes, backslashes, a newline, an escape and a bidi override, then 5,000 characters.
    let name = format!(r#"a\"b\\c\nd\u001b\u202ee{}"#, "x".repeat(5_000));
    home.session(1, "odd", &format!(r#","name":"{name}""#));
    let line = home.report().unwrap();
    assert!(line.chars().count() < 300, "{line}");
    let kept = format!(r#"a"b\c de{}…"#, "x".repeat(MAX_LABEL - 9));
    assert_eq!(column(&line, "name"), [kept]);
}

#[test]
fn hostile_folders_are_clipped_too() {
    let mut long = session(Activity::Working);
    long.cwd = PathBuf::from(format!("/work/{}", "f".repeat(200)));
    let got = entry(&long, &file(None), NOW);
    assert_eq!(got.folder, format!("{}…", "f".repeat(MAX_LABEL - 1)));
}

#[test]
fn hook_events_decide_the_state_and_old_event_files_survive_the_read() {
    let home = Home::new();
    home.session(1, "asks", r#","status":"busy","statusUpdatedAt":1000"#);
    let state_dir = home.paths().state_dir;
    let event = |id: &str| {
        let line = format!(
            r#"{{"v":1,"ts":999940000,"event":"PermissionRequest","session":"{id}","tool":"Bash","detail":"secret words"}}"#
        );
        let path = format!(".local/state/ccworld/events/{id}.jsonl");
        home.dir.write(&path, &(line + "\n"))
    };
    event("asks");
    // A dead session's file, old enough that the fleet view would prune it.
    let old = event("ended");
    fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(1))
        .unwrap();
    fs::set_permissions(&state_dir, fs::Permissions::from_mode(0o700)).unwrap();
    let line = home.report().unwrap();
    assert_eq!(column(&line, "state"), ["waiting"]);
    assert_eq!(column(&line, "since_s"), ["60"]);
    assert!(!line.contains("secret") && !line.contains("Bash"), "{line}");
    assert!(old.is_file());
}

#[test]
fn a_live_session_blocked_for_a_quarter_hour_is_still_waiting() {
    let home = Home::new();
    home.session(1, "asks", r#","status":"busy","statusUpdatedAt":1000"#);
    let line = r#"{"v":1,"ts":999100000,"event":"PermissionRequest","session":"asks"}"#;
    let path = home.dir.write(
        ".local/state/ccworld/events/asks.jsonl",
        &format!("{line}\n"),
    );
    // Quiet for longer than a file of a session not known to be live is read for.
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_millis(NOW - 900_000))
        .unwrap();
    let state_dir = home.paths().state_dir;
    fs::set_permissions(state_dir, fs::Permissions::from_mode(0o700)).unwrap();
    let line = home.report().unwrap();
    assert_eq!(column(&line, "state"), ["waiting"]);
    assert_eq!(column(&line, "since_s"), ["900"]);
}

#[test]
fn a_session_directory_that_cannot_be_listed_is_an_error_not_an_empty_list() {
    let home = Home::new();
    // A file where the directory belongs fails to list for every user, root included.
    home.dir.write(".claude/sessions", "");
    let reason = home.report().unwrap_err();
    assert!(reason.contains("cannot list the sessions"), "{reason}");
}

#[test]
fn a_state_directory_others_can_write_is_refused() {
    let home = Home::new();
    let state_dir = home.paths().state_dir;
    fs::create_dir_all(&state_dir).unwrap();
    fs::set_permissions(&state_dir, fs::Permissions::from_mode(0o777)).unwrap();
    let reason = home.report().unwrap_err();
    assert!(reason.contains("state directory"), "{reason}");
}

#[test]
fn a_probe_that_cannot_run_is_an_error_not_an_empty_list() {
    let home = Home::new();
    home.session(1, "a", "");
    let blind: Probe = Box::new(|_, _| None);
    let reason = report(&home.paths(), home.uid, blind, NOW).unwrap_err();
    assert!(reason.contains("running"), "{reason}");
}

#[test]
fn the_keeper_is_not_listed_as_another_session_but_one_named_keeper_is() {
    let home = Home::new();
    // The keeper's process after a `/clear`: its session id is no longer the launched one.
    home.session(4, "cleared", r#","name":"keeper""#);
    home.session(5, "named", r#","name":"keeper""#);
    let state = home.paths().state_dir;
    fs::create_dir_all(&state).unwrap();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(state.join("ccworld_keeper.tab"), "launched\n4\nat noon\n").unwrap();
    let line = home.report().unwrap();
    assert_eq!(column(&line, "id"), ["named"]);
    assert_eq!(column(&line, "name"), ["keeper"]);
}

#[test]
fn a_keeper_the_settings_name_is_listed_flagged_and_no_other_session_is() {
    let home = Home::new();
    home.session(4, "mine", r#","name":"my keeper""#);
    home.session(5, "other", "");
    let id_file = home.dir.write("keeper-id", "mine\n");
    let settings = format!(r#"{{"keeper":{{"session_file":"{}"}}}}"#, id_file.display());
    home.dir.write(".config/ccworld/settings.json", &settings);
    let line = home.report().unwrap();
    let flags: Vec<(String, Option<bool>)> = parsed(&line)
        .get("sessions")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .map(|s| {
            let id = s.get("id").and_then(Value::as_str).unwrap().to_string();
            (id, s.get("keeper").and_then(Value::as_bool))
        })
        .collect();
    assert_eq!(
        flags,
        [
            ("mine".to_string(), Some(true)),
            ("other".to_string(), None)
        ]
    );
    assert_eq!(column(&line, "name"), ["my keeper", ""]);
}

#[test]
fn a_session_file_that_names_nothing_alive_changes_nothing_in_the_object() {
    let home = Home::new();
    home.session(5, "other", "");
    home.session(200, "mine", "");
    let id_file = home.dir.write("keeper-id", "mine\n");
    let settings = format!(r#"{{"keeper":{{"session_file":"{}"}}}}"#, id_file.display());
    home.dir.write(".config/ccworld/settings.json", &settings);
    let line = home.report().unwrap();
    assert_eq!(column(&line, "id"), ["other"]);
    assert!(!line.contains("keeper"), "{line}");
}

#[test]
fn an_ended_turn_works_while_agents_do_and_is_idle_after() {
    let ended = |agents| Activity::Background {
        since_ms: 1,
        agents,
        tasks: 1,
        seen: false,
    };
    assert_eq!(state(ended(1)), State::Working);
    assert_eq!(state(ended(0)), State::Idle);
}
