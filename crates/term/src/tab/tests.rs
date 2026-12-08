//! `open_or_focus` against a fake kitty that keeps its windows, and a fake process table.
//! Every environment names the fake socket or an empty temp directory, so no test can reach
//! a real terminal.

use super::*;
use crate::rc::tests::serving_kitty;
use crate::testutil::TempDir;
use ccworld_json::{Value, parse, write::quote};
use std::collections::HashMap;
use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;

mod more;

const MARK: &str = "mark";
/// The pid the fake gives the program it starts. It is above any pid a system hands out.
const NEW_PID: u32 = 4_000_000_000;

/// One window of the fake.
struct Win {
    id: u64,
    pid: u32,
    front: Vec<u32>,
    var: Option<String>,
}

fn win(id: u64, pid: u32, front: &[u32], var: Option<&str>) -> Win {
    Win {
        id,
        pid,
        front: front.to_vec(),
        var: var.map(str::to_string),
    }
}

#[derive(Default)]
struct Fake {
    windows: Vec<Win>,
    /// Every command received, whole.
    got: Vec<Value>,
    /// A command that is refused.
    refuse: Option<&'static str>,
}

impl Fake {
    fn answer(&mut self, command: &Value) -> String {
        self.got.push(command.clone());
        let name = command.get("cmd").and_then(Value::as_str).unwrap();
        if self.refuse == Some(name) {
            return r#"{"ok":false,"error":"no"}"#.to_string();
        }
        let payload = command.get("payload").unwrap();
        match name {
            "ls" => return format!(r#"{{"ok":true,"data":{}}}"#, quote(&self.ls())),
            "launch" => {
                let var = payload.get("var").and_then(Value::as_array).unwrap();
                let (_, value) = var[0].as_str().unwrap().split_once('=').unwrap();
                self.windows.push(win(90, NEW_PID, &[NEW_PID], Some(value)));
            }
            "close-window" => {
                let gone = payload.get("match").and_then(Value::as_str).unwrap();
                self.windows.retain(|w| format!("id:{}", w.id) != gone);
            }
            _ => {}
        }
        r#"{"ok":true}"#.to_string()
    }

    fn ls(&self) -> String {
        let window = |w: &Win| {
            let front: Vec<String> = w
                .front
                .iter()
                .map(|p| format!(r#"{{"pid":{p}}}"#))
                .collect();
            let vars = w.var.as_ref().map_or_else(String::new, |value| {
                format!("{}:{}", quote(MARK), quote(value))
            });
            format!(
                r#"{{"id":{},"pid":{},"foreground_processes":[{}],"user_vars":{{{vars}}}}}"#,
                w.id,
                w.pid,
                front.join(",")
            )
        };
        let windows: Vec<String> = self.windows.iter().map(window).collect();
        format!(
            r#"[{{"id":1,"tabs":[{{"id":2,"windows":[{}]}}]}}]"#,
            windows.join(",")
        )
    }
}

/// A process table: the start time of each pid that runs.
#[derive(Default)]
struct Procs(HashMap<u32, String>);

impl ProcessInfo for Procs {
    fn environ(&self, _pid: u32) -> Option<String> {
        None
    }
    fn parent(&self, _pid: u32, _end: Instant) -> Option<u32> {
        None
    }
    fn started(&self, pids: &[u32], _end: Instant) -> HashMap<u32, String> {
        // A table that can be read lists the process asking.
        let own = std::process::id();
        let since = |pid: &u32| self.0.get(pid).cloned();
        let known = |pid: &u32| Some((*pid, since(pid).or((*pid == own).then(String::new))?));
        pids.iter().filter_map(known).collect()
    }
}

fn running(pid: u32, since: &str) -> Procs {
    Procs(HashMap::from([(pid, since.to_string())]))
}

struct World {
    dir: TempDir,
    env: BTreeMap<String, String>,
    uid: u32,
    fake: Arc<Mutex<Fake>>,
}

impl World {
    fn new(windows: Vec<Win>) -> World {
        let dir = TempDir::new("tab");
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let fake = Arc::new(Mutex::new(Fake {
            windows,
            ..Fake::default()
        }));
        let served = Arc::clone(&fake);
        let socket = serving_kitty(&dir, move |c| served.lock().unwrap().answer(c));
        let env = env(&dir, &[("CCWORLD_KITTY_SOCKET", socket.to_str().unwrap())]);
        let uid = fs::metadata(dir.path()).unwrap().uid();
        World {
            dir,
            env,
            uid,
            fake,
        }
    }

    fn request(&self) -> TabRequest<'_> {
        TabRequest {
            env: &self.env,
            own_uid: self.uid,
            state_dir: self.dir.path(),
            mark: MARK,
        }
    }

    /// Asks for the tab, launching session `new` if one is needed.
    fn ask(&self, procs: &Procs) -> Result<Outcome, Reason> {
        run(&self.request(), procs, &mut || Ok(program("new")))
    }

    fn record(&self) -> String {
        fs::read_to_string(self.dir.path().join("mark.tab")).unwrap()
    }

    fn set_record(&self, text: &str) {
        self.dir.write("mark.tab", text);
    }

    /// The names of the commands received.
    fn commands(&self) -> Vec<String> {
        let fake = self.fake.lock().unwrap();
        let name = |c: &Value| c.get("cmd").and_then(Value::as_str).unwrap().to_string();
        fake.got.iter().map(name).collect()
    }

    /// The payload of the first command called `name`.
    fn payload(&self, name: &str) -> Value {
        let fake = self.fake.lock().unwrap();
        let is = |c: &&Value| c.get("cmd").and_then(Value::as_str) == Some(name);
        let command = fake.got.iter().find(is).unwrap();
        command.get("payload").unwrap().clone()
    }

    fn window_ids(&self) -> Vec<u64> {
        self.fake
            .lock()
            .unwrap()
            .windows
            .iter()
            .map(|w| w.id)
            .collect()
    }
}

fn program(session: &str) -> TabProgram {
    TabProgram {
        session: session.to_string(),
        program: PathBuf::from("/opt/tools/agent"),
        args: vec!["--session-id".into(), session.into()],
        directory: PathBuf::from("/srv/work"),
        env: vec![("PATH".to_string(), "/opt/tools".to_string())],
    }
}

/// An environment that can reach no terminal but the one `pairs` describes.
fn env(dir: &TempDir, pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    let mut env = BTreeMap::from([("TMPDIR".to_string(), dir.path().display().to_string())]);
    for (name, value) in pairs {
        env.insert((*name).to_string(), (*value).to_string());
    }
    env
}

fn never() -> Result<TabProgram, String> {
    Err("not to be asked".to_string())
}

#[test]
fn a_tab_is_opened_when_none_exists() {
    let w = World::new(vec![win(7, 50, &[50], None)]);
    let got = w.ask(&running(NEW_PID, "at noon"));
    assert_eq!(got, Ok(Outcome::Opened));
    assert_eq!(w.commands(), ["ls", "launch", "ls"]);
    let want = parse(
        r#"{"args":["/opt/tools/agent","--session-id","new"],"type":"tab","cwd":"/srv/work",
            "var":["mark=new"],"env":["PATH=/opt/tools"]}"#,
    )
    .unwrap();
    assert_eq!(w.payload("launch"), want);
    assert_eq!(w.record(), format!("new\n{NEW_PID}\nat noon\n"));
    let mode = fs::metadata(w.dir.path().join("mark.tab")).unwrap().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn a_live_tab_is_focused() {
    let w = World::new(vec![
        win(6, 40, &[40], None),
        win(7, 50, &[51, 50], Some("old")),
    ]);
    w.set_record("old\n50\nat noon\n");
    let got = run(&w.request(), &Procs::default(), &mut never);
    assert_eq!(got, Ok(Outcome::Focused));
    assert_eq!(w.commands(), ["ls", "focus-window"]);
    let want = parse(r#"{"match":"id:7"}"#).unwrap();
    assert_eq!(w.payload("focus-window"), want);
    assert_eq!(w.record(), "old\n50\nat noon\n");
}

#[test]
fn pressing_twice_opens_one_tab_and_then_focuses_it() {
    let w = World::new(Vec::new());
    // No start time can be read, as when `ps` is missing.
    assert_eq!(w.ask(&Procs::default()), Ok(Outcome::Opened));
    assert_eq!(w.record(), format!("new\n{NEW_PID}\n\n"));
    assert_eq!(w.ask(&Procs::default()), Ok(Outcome::Focused));
    assert_eq!(w.commands(), ["ls", "launch", "ls", "ls", "focus-window"]);
}

#[test]
fn a_record_without_a_pid_still_knows_the_window_by_its_mark() {
    let w = World::new(vec![win(7, 50, &[50], Some("old"))]);
    w.set_record("old\n");
    assert_eq!(w.ask(&Procs::default()), Ok(Outcome::Focused));
}

#[test]
fn a_running_process_is_live_even_when_the_window_does_not_list_it() {
    let w = World::new(vec![win(7, 50, &[], Some("old"))]);
    w.set_record("old\n50\nat noon\n");
    assert_eq!(w.ask(&running(50, "at noon")), Ok(Outcome::Focused));
}

#[test]
fn a_dead_window_that_still_carries_the_mark_is_replaced() {
    let dead = [
        // The process is gone and the window stayed.
        (win(7, 50, &[], Some("old")), "old\n50\nat noon\n"),
        // The window carries a session that is not the recorded one.
        (win(7, 50, &[], Some("stray")), "old\n50\nat noon\n"),
        // The window was started as another process.
        (win(7, 60, &[], Some("old")), "old\n50\nat noon\n"),
        // Nothing says what was launched.
        (win(7, 50, &[], Some("old")), ""),
    ];
    for (window, record) in dead {
        let w = World::new(vec![window, win(8, 40, &[40], None)]);
        w.set_record(record);
        assert_eq!(w.ask(&Procs::default()), Ok(Outcome::Opened), "{record}");
        assert_eq!(w.commands(), ["ls", "close-window", "launch", "ls"]);
        assert_eq!(w.window_ids(), [8, 90]);
    }
}

#[test]
fn a_reused_pid_is_not_the_launched_process() {
    let w = World::new(Vec::new());
    w.set_record("old\n50\nat noon\n");
    assert_eq!(w.ask(&running(50, "later")), Ok(Outcome::Opened));
}

#[test]
fn a_running_process_with_no_window_here_stops_a_second_launch() {
    let w = World::new(vec![win(7, 60, &[60], None)]);
    w.set_record("old\n50\nat noon\n");
    assert_eq!(w.ask(&running(50, "at noon")), Err(Reason::Elsewhere));
    assert_eq!(w.commands(), ["ls"]);
}

#[test]
fn a_call_waits_for_the_one_holding_the_lock_and_opens_no_second_tab() {
    let w = World::new(Vec::new());
    let (done, result) = mpsc::channel();
    thread::scope(|scope| {
        // Held inside the scope, so that a failed assertion lets go before the join.
        let first = locked(&w.dir.path().join("mark.tab"), LOCK_WAIT).unwrap();
        scope.spawn(|| done.send(w.ask(&Procs::default())).unwrap());
        assert!(result.recv_timeout(Duration::from_millis(300)).is_err());
        assert_eq!(w.commands(), Vec::<String>::new());
        // What the holder does before it lets go.
        w.fake.lock().unwrap().windows = vec![win(7, 50, &[50], Some("first"))];
        w.set_record("first\n50\n\n");
        drop(first);
        assert_eq!(result.recv().unwrap(), Ok(Outcome::Focused));
    });
    assert_eq!(w.commands(), ["ls", "focus-window"]);
}

#[test]
fn calls_at_the_same_time_open_one_tab() {
    let w = World::new(Vec::new());
    let got: Vec<_> = thread::scope(|scope| {
        let calls: Vec<_> = (0..4)
            .map(|_| scope.spawn(|| w.ask(&Procs::default())))
            .collect();
        calls.into_iter().map(|c| c.join().unwrap()).collect()
    });
    let opened = got.iter().filter(|r| **r == Ok(Outcome::Opened)).count();
    let focused = got.iter().filter(|r| **r == Ok(Outcome::Focused)).count();
    assert_eq!((opened, focused), (1, 3), "{got:?}");
}

#[test]
fn a_refused_plan_closes_and_opens_nothing() {
    let w = World::new(vec![win(7, 50, &[], Some("old"))]);
    let got = run(&w.request(), &Procs::default(), &mut never);
    assert_eq!(got, Err(Reason::Refused("not to be asked".to_string())));
    assert_eq!(w.commands(), ["ls"]);
    assert_eq!(w.record(), "");
}

#[test]
fn an_argument_that_is_not_text_is_refused_before_anything_is_closed() {
    let bytes = || OsString::from_vec(vec![b'a', 0xff]);
    let in_args = TabProgram {
        args: vec![bytes()],
        ..program("new")
    };
    let in_directory = TabProgram {
        directory: PathBuf::from(bytes()),
        ..program("new")
    };
    for bad in [in_args, in_directory] {
        let w = World::new(vec![win(7, 50, &[], Some("old"))]);
        let got = run(&w.request(), &Procs::default(), &mut || Ok(bad.clone()));
        assert_eq!(got, Err(Reason::Refused("a\u{fffd} is not UTF-8".into())));
        assert_eq!(w.commands(), ["ls"]);
    }
}

#[test]
fn a_refused_command_is_the_reason() {
    let cases = [
        ("ls", ""),
        ("focus-window", "old\n50\n\n"),
        ("close-window", ""),
        ("launch", ""),
    ];
    for (refused, record) in cases {
        // Only a dead window gets as far as being closed or replaced.
        let front: &[u32] = if matches!(refused, "close-window" | "launch") {
            &[]
        } else {
            &[50]
        };
        let w = World::new(vec![win(7, 50, front, Some("old"))]);
        w.set_record(record);
        w.fake.lock().unwrap().refuse = Some(refused);
        let want = Err(Reason::Failed("kitty refused: no".to_string()));
        assert_eq!(w.ask(&Procs::default()), want, "{refused}");
        assert_eq!(w.commands().last().map(String::as_str), Some(refused));
    }
}

#[test]
fn a_launch_that_fails_leaves_its_session_on_record() {
    let w = World::new(Vec::new());
    w.fake.lock().unwrap().refuse = Some("launch");
    assert!(w.ask(&Procs::default()).is_err());
    assert_eq!(w.record(), "new\n\n\n");
}

#[test]
fn a_state_directory_that_cannot_be_used_is_the_reason() {
    let w = World::new(Vec::new());
    let missing = w.dir.path().join("none");
    let request = TabRequest {
        state_dir: &missing,
        ..w.request()
    };
    let got = run(&request, &Procs::default(), &mut never);
    let words = got.unwrap_err().to_string();
    assert!(words.starts_with("cannot use "), "{words}");
    assert!(words.contains("none/mark.tab"), "{words}");
    assert_eq!(w.commands(), Vec::<String>::new());
}

#[test]
fn another_terminal_and_remote_control_off_each_give_their_reason_and_do_nothing() {
    let dir = TempDir::new("tab-off");
    let ask = |pairs: &[(&str, &str)]| {
        let env = env(&dir, pairs);
        let request = TabRequest {
            env: &env,
            own_uid: 0,
            state_dir: dir.path(),
            mark: MARK,
        };
        open_or_focus(&request, &mut never)
    };
    for other in [&[][..], &[("TERM", "xterm-256color")]] {
        assert_eq!(ask(other), Err(Reason::Unsupported));
    }
    for ours in [
        ("TERM", "xterm-kitty"),
        ("KITTY_PID", "1"),
        ("KITTY_WINDOW_ID", "3"),
    ] {
        let want = Reason::RemoteOff("kitty remote control socket not found".to_string());
        assert_eq!(ask(&[ours]), Err(want), "{ours:?}");
    }
    assert!(!dir.path().join("mark.tab").exists());
}

#[test]
fn the_public_call_opens_and_focuses_over_the_socket() {
    let w = World::new(Vec::new());
    let ask = || open_or_focus(&w.request(), &mut || Ok(program("new")));
    assert_eq!(ask(), Ok(Outcome::Opened));
    assert_eq!(ask(), Ok(Outcome::Focused));
}

#[test]
fn each_reason_has_its_words() {
    let words = |r: Reason| r.to_string();
    assert_eq!(
        words(Reason::Unsupported),
        "opening a tab works only in kitty"
    );
    assert_eq!(
        words(Reason::RemoteOff("why".into())),
        "kitty remote control is off (why): turn it on and restart kitty"
    );
    assert_eq!(
        words(Reason::Elsewhere),
        "it is already running in a window that cannot be reached from here"
    );
    assert_eq!(words(Reason::Failed("broke".into())), "broke");
    assert_eq!(words(Reason::Refused("would not".into())), "would not");
}
