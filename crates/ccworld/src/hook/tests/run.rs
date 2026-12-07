//! Tests for `run_hook`: what lands on disk, oversized and endless input, and pruning.

use super::*;

const DAY_MS: u64 = 24 * 3600 * 1000;

struct State {
    tmp: TempDir,
    events: PathBuf,
    statusline: PathBuf,
    sessions: PathBuf,
}

impl State {
    /// A state with an empty, readable sessions directory.
    fn new() -> State {
        let tmp = TempDir::new("hook");
        let events = tmp.path().join("events");
        let statusline = tmp.path().join("statusline");
        let sessions = tmp.path().join("sessions");
        fs::create_dir(&sessions).unwrap();
        State {
            tmp,
            events,
            statusline,
            sessions,
        }
    }

    /// Writes a session file naming `id`, as a live session of Claude Code has.
    fn live(&self, pid: u32, id: &str) {
        let text = format!(r#"{{"pid":{pid},"sessionId":"{id}","cwd":"/srv/a"}}"#);
        fs::write(self.sessions.join(format!("{pid}.json")), text).unwrap();
    }

    fn uid(&self) -> u32 {
        fs::metadata(self.tmp.path()).unwrap().uid()
    }

    fn run(&self, stdin: &mut dyn Read) {
        let dirs = HookDirs {
            events: &self.events,
            statusline: &self.statusline,
            sessions: &self.sessions,
            uid: self.uid(),
        };
        run_hook(stdin, &dirs, NOW);
    }

    fn run_text(&self, text: &str) {
        self.run(&mut text.as_bytes());
    }

    fn lines(&self, session: &str) -> Vec<EventLine> {
        let path = self.events.join(format!("{session}.jsonl"));
        let text = crate::sys::read_capped(&path, 1 << 20).unwrap().unwrap();
        text.lines().map(|l| decode(l).unwrap()).collect()
    }

    fn event_files(&self) -> Vec<String> {
        let Ok(dir) = fs::read_dir(&self.events) else {
            return Vec::new();
        };
        dir.map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect()
    }
}

/// Yields `head`, then `x` up to `len` bytes in all, without holding them.
struct Lazy {
    head: Vec<u8>,
    len: u64,
    pos: u64,
}

impl Lazy {
    fn new(head: &str, len: u64) -> Lazy {
        Lazy {
            head: head.as_bytes().to_vec(),
            len,
            pos: 0,
        }
    }
}

impl Read for Lazy {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = buf.len().min(usize::try_from(self.len - self.pos).unwrap());
        for (i, b) in buf.iter_mut().take(n).enumerate() {
            let at = usize::try_from(self.pos).unwrap() + i;
            *b = self.head.get(at).copied().unwrap_or(b'x');
        }
        self.pos += n as u64;
        Ok(n)
    }
}

/// A file at `path`, last modified `age_ms` before [`NOW`].
fn aged(path: &Path, age_ms: u64) {
    if let Some(parent) = path.parent() {
        std::os::unix::fs::DirBuilderExt::mode(fs::DirBuilder::new().recursive(true), 0o700)
            .create(parent)
            .unwrap();
    }
    let file = File::create(path).unwrap();
    file.set_modified(UNIX_EPOCH + Duration::from_millis(NOW - age_ms))
        .unwrap();
}

const PROMPT_HEAD: &str = concat!(
    r#"{"session_id":"s1","transcript_path":"/srv/a/s1.jsonl","cwd":"/srv/a","#,
    r#""hook_event_name":"UserPromptSubmit","prompt":""#
);

fn start(source: &str) -> String {
    format!(
        "{}{}{source}\"}}",
        r#"{"session_id":"s1","transcript_path":"/srv/a/s1.jsonl","cwd":"/srv/a","#,
        r#""hook_event_name":"SessionStart","source":""#,
    )
}

#[test]
fn the_constants_hold_the_specified_values() {
    assert_eq!(MAX_INPUT, 16_777_216);
    assert_eq!(MAX_DRAIN, 67_108_864);
    assert_eq!(PRUNE_AGE_MS, 604_800_000);
    assert_eq!(LIVE_PRUNE_AGE_MS, 2_592_000_000);
    assert_eq!(PRUNE_MAX_ENTRIES, 256);
}

#[test]
fn a_payload_appends_one_line_to_its_sessions_file() {
    let st = State::new();
    st.run_text(r#"{"session_id":"s1","hook_event_name":"Stop","last_assistant_message":"x"}"#);
    let want = EventLine {
        ts_ms: NOW,
        event: "Stop".to_string(),
        session_id: "s1".to_string(),
        ..EventLine::default()
    };
    assert_eq!(st.lines("s1"), vec![want]);
    assert_eq!(st.event_files(), vec!["s1.jsonl".to_string()]);
}

#[test]
fn a_payload_nested_past_the_json_depth_still_appends_its_header() {
    let st = State::new();
    let depth = 200;
    let text = format!(
        r#"{{"agent_id":"a1","session_id":"s1","hook_event_name":"PostToolUse","tool_response":{}0{}}}"#,
        "[".repeat(depth),
        "]".repeat(depth)
    );
    assert!(parse(&text).is_err());
    st.run_text(&text);
    let want = EventLine {
        ts_ms: NOW,
        event: "PostToolUse".to_string(),
        session_id: "s1".to_string(),
        agent_id: Some("a1".to_string()),
        ..EventLine::default()
    };
    assert_eq!(st.lines("s1"), vec![want]);
}

#[test]
fn valid_json_refused_for_its_own_fields_does_not_fall_back_to_a_nested_header() {
    let st = State::new();
    let text = r#"{"tool_input":{"session_id":"s2"},"session_id":"../x","hook_event_name":"Stop"}"#;
    assert!(parse(text).is_ok());
    st.run_text(text);
    st.run_text(r#"{"tool_input":{"session_id":"s2"},"session_id":"s1"}"#);
    assert_eq!(st.event_files(), Vec::<String>::new());
}

#[test]
fn garbage_or_an_unsafe_session_writes_nothing() {
    let st = State::new();
    st.run(&mut &b"\xff\x00{{{ not json"[..]);
    st.run_text(r#"{"session_id":"../x","hook_event_name":"Stop"}"#);
    st.run_text("");
    assert_eq!(st.event_files(), Vec::<String>::new());
    assert!(!st.tmp.path().join("x.jsonl").exists());
}

#[test]
fn invalid_utf8_inside_a_string_is_replaced_not_refused() {
    let st = State::new();
    let mut text = br#"{"session_id":"s1","hook_event_name":"Stop","error":"a"#.to_vec();
    text.extend_from_slice(b"\xff\"}");
    st.run(&mut &text[..]);
    // The replacement char then goes through `clean`, which draws it as `?`.
    assert_eq!(st.lines("s1")[0].error, Some("a?".to_string()));
}

#[test]
fn a_directory_owned_by_someone_else_gets_nothing() {
    let st = State::new();
    let dirs = HookDirs {
        events: &st.events,
        statusline: &st.statusline,
        sessions: &st.sessions,
        uid: st.uid() + 1,
    };
    run_hook(
        &mut &br#"{"session_id":"s1","hook_event_name":"Stop"}"#[..],
        &dirs,
        NOW,
    );
    assert_eq!(st.event_files(), Vec::<String>::new());
}

#[test]
fn an_input_one_byte_over_the_cap_writes_the_header_only_and_is_drained() {
    let st = State::new();
    let mut stdin = Lazy::new(PROMPT_HEAD, MAX_INPUT + 1);
    st.run(&mut stdin);
    assert_eq!(stdin.pos, MAX_INPUT + 1);
    let want = EventLine {
        ts_ms: NOW,
        event: "UserPromptSubmit".to_string(),
        session_id: "s1".to_string(),
        ..EventLine::default()
    };
    assert_eq!(st.lines("s1"), vec![want]);
}

#[test]
fn an_oversized_subagent_payload_keeps_its_agent_id() {
    let st = State::new();
    let head = concat!(
        r#"{"session_id":"s1","transcript_path":"/srv/a/s1.jsonl","cwd":"/srv/a","#,
        r#""agent_id":"ag1","agent_type":"general-purpose","hook_event_name":"PostToolUse","#,
        r#""tool_name":"Read","tool_input":{"file_path":"/srv/a/big"},"tool_response":""#
    );
    st.run(&mut Lazy::new(head, MAX_INPUT + 1));
    let got = st.lines("s1");
    assert_eq!(got[0].event, "PostToolUse");
    assert_eq!(got[0].agent_id, Some("ag1".to_string()));
    assert_eq!(got[0].detail, None);
}

#[test]
fn an_input_of_exactly_the_cap_is_parsed_whole() {
    let st = State::new();
    let mut text = concat!(
        r#"{"session_id":"s1","hook_event_name":"PreToolUse","tool_name":"Bash","#,
        r#""tool_input":{"command":"ls -la"},"tool_use_id":"toolu_1"}"#
    )
    .as_bytes()
    .to_vec();
    text.resize(usize::try_from(MAX_INPUT).unwrap(), b' ');
    st.run(&mut &text[..]);
    let got = st.lines("s1");
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].detail, Some("ls -la".to_string()));
    assert_eq!(got[0].tool_use_id, Some("toolu_1".to_string()));
}

#[test]
fn an_endless_input_is_read_only_up_to_the_drain_cap() {
    let st = State::new();
    let mut stdin = Lazy::new(PROMPT_HEAD, MAX_DRAIN + 1);
    st.run(&mut stdin);
    assert_eq!(stdin.pos, MAX_DRAIN);
    assert_eq!(st.lines("s1").len(), 1);
}

#[test]
fn an_oversized_header_past_the_scan_window_writes_nothing() {
    let st = State::new();
    let filler = "y".repeat(64 * 1024);
    let head = format!(r#"{{"cwd":"{filler}","session_id":"s1","hook_event_name":"Stop","x":""#);
    let mut stdin = Lazy::new(&head, MAX_INPUT + 1);
    st.run(&mut stdin);
    assert_eq!(stdin.pos, MAX_INPUT + 1);
    assert_eq!(st.event_files(), Vec::<String>::new());
}

#[test]
fn an_oversized_header_ending_inside_the_scan_window_is_found() {
    let st = State::new();
    let filler = "y".repeat(60 * 1024);
    let head = format!(r#"{{"cwd":"{filler}","session_id":"s1","hook_event_name":"Stop","x":""#);
    st.run(&mut Lazy::new(&head, MAX_INPUT + 1));
    assert_eq!(st.lines("s1")[0].event, "Stop");
}

#[test]
fn a_startup_prunes_old_files_and_keeps_young_ones_and_its_own() {
    let st = State::new();
    aged(&st.events.join("x.jsonl"), 8 * DAY_MS);
    aged(&st.events.join("x.jsonl.1"), 8 * DAY_MS);
    aged(&st.events.join("young.jsonl"), 6 * DAY_MS);
    aged(&st.events.join("s1.jsonl"), 8 * DAY_MS);
    aged(&st.statusline.join("y.json"), 8 * DAY_MS);
    aged(&st.statusline.join("z.json"), 6 * DAY_MS);
    st.run_text(&start("startup"));
    let mut events = st.event_files();
    events.sort();
    assert_eq!(events, vec!["s1.jsonl", "young.jsonl"]);
    assert!(!st.statusline.join("y.json").exists());
    assert!(st.statusline.join("z.json").exists());
    assert_eq!(st.lines("s1")[0].source, Some("startup".to_string()));
}

#[test]
fn a_startup_keeps_a_live_sessions_files_until_30_days() {
    let st = State::new();
    st.live(41, "live");
    st.live(42, "long");
    aged(&st.events.join("live.jsonl"), 30 * DAY_MS);
    aged(&st.statusline.join("live.json"), 8 * DAY_MS);
    aged(&st.events.join("long.jsonl"), 30 * DAY_MS + 1);
    aged(&st.events.join("dead.jsonl"), 7 * DAY_MS + 1);
    st.run_text(&start("startup"));
    let mut events = st.event_files();
    events.sort();
    assert_eq!(events, vec!["live.jsonl", "s1.jsonl"]);
    assert!(st.statusline.join("live.json").exists());
}

#[test]
fn a_startup_without_a_readable_sessions_directory_prunes_nothing() {
    let st = State::new();
    fs::remove_dir(&st.sessions).unwrap();
    aged(&st.events.join("x.jsonl"), 40 * DAY_MS);
    aged(&st.statusline.join("y.json"), 40 * DAY_MS);
    st.run_text(&start("startup"));
    assert!(st.events.join("x.jsonl").exists());
    assert!(st.statusline.join("y.json").exists());
    assert_eq!(st.lines("s1").len(), 1);
}

#[test]
fn other_session_starts_and_events_do_not_prune() {
    let st = State::new();
    aged(&st.events.join("x.jsonl"), 8 * DAY_MS);
    aged(&st.statusline.join("y.json"), 8 * DAY_MS);
    st.run_text(&start("resume"));
    st.run_text(&start("clear"));
    st.run_text(r#"{"session_id":"s1","hook_event_name":"PreCompact","source":"startup"}"#);
    assert!(st.events.join("x.jsonl").exists());
    assert!(st.statusline.join("y.json").exists());
    assert_eq!(st.lines("s1").len(), 3);
}

#[test]
fn a_statusline_dir_that_is_a_link_is_not_pruned() {
    let st = State::new();
    let elsewhere = st.tmp.path().join("elsewhere");
    aged(&elsewhere.join("y.json"), 8 * DAY_MS);
    std::os::unix::fs::symlink(&elsewhere, &st.statusline).unwrap();
    aged(&st.events.join("x.jsonl"), 8 * DAY_MS);
    st.run_text(&start("startup"));
    assert!(elsewhere.join("y.json").exists());
    assert!(!st.events.join("x.jsonl").exists());
}
